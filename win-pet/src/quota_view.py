"""Embedded, isolated presenter for Zhongshu v1. Never emit the input record."""
import json
import math
import contextlib
import io
import os
import runpy
import threading
import sys
import time


def stamp(t):
    return time.strftime("%m/%d %H:%M", time.localtime(t))


def number(v):
    return type(v) in (int, float) and 0 <= v <= 10**15


def display(v):
    if 0 < v < .01:
        return "<0.01"
    return f"{v:,.2f}".rstrip("0").rstrip(".")


def amount_bar(value, limit, minimum=100):
    if number(limit) and limit > 0 and limit >= value:
        return 100 * value / limit
    # Absent a plan limit, use the nearest enclosing 1/2/5 scale.
    base = 10 ** math.floor(math.log10(max(value, minimum)))
    cap = next(base * step for step in (1,2,5,10) if base * step >= value)
    return 100 * value / cap


def amount_row(label, w, end, *, currency=False):
    v, limit = w["remaining"], w.get("limit")
    scale = "" if number(limit) and limit >= v and limit > 0 else "~"
    # Currency is often a single-digit amount. Keep the same 1/2/5 steps
    # as points, but start at one currency unit instead of 100 points.
    value = display(v) if currency else display(v)+" 分"
    return [label, value, amount_bar(v, limit, 1 if currency else 100), scale, end]


def render(doc, key, now):
    if type(doc["version"]) is not int or doc["version"] != 1:
        raise ValueError()
    a, = [x for x in doc["agents"] if x["agent"] == key]
    event = ""
    at = a.get("event_at")
    if type(at) is int and 0 < at <= now and a.get("signal") in ("recent", "stale"):
        action = {"done": "收到结果", "dispatch": "尝试派单", "check": "待核查"}.get(a.get("event"))
        if action:
            event = ("历史" if now-at >= 300 or a["signal"] == "stale" else "近期") + " · " + action + "  " + stamp(at)
    rows = []
    status = "暂无额度数据"
    if key == "dsh":
        status = "暂无余额数据"
    if a.get("quota_status") == "unavailable":
        status = "刷新失败"
    if a.get("account_mismatch") or a.get("scope_mismatch"):
        return ["请重新刷新", event, []]
    if a.get("cache_error"):
        return ["请重新刷新", event, []]
    t = a.get("observed_at")
    source = {"gpt":"codex_cli", "agy":"agy_cli"}.get(key)
    desktop = key=="gpt" and a.get("source")=="codex_desktop" and a.get("scope")=="desktop_event"
    balance = key=="dsh" and a.get("source")=="deepseek_official" and a.get("scope")=="explicit_api" and a.get("resource_kind")=="balance"
    if key=="dsh" and a.get("reason")=="provider_unverified":
        status="未绑定余额接口"
    if key=="dsh" and a.get("reason")=="no_authorized_key":
        status="官方余额查询未授权"
    cli=source and a.get("source")==source and a.get("scope")=="cli_only"
    points=key=="wb" and a.get("source") and a.get("resource_kind")=="points"
    ok=(a.get("quota_status") in ("observed","cached") and type(t) is int and 0<t<=now
        and (desktop or balance or cli or points))
    if ok:
        until = a.get("expires_at")
        if until is None:
            until = t+300
        if type(until) is not int:
            raise ValueError()
        status = "记录已过期"
        for w in a.get("quota") or []:
            deadlines = [until, t+300]
            for reset in (a.get("reset_at"),w.get("reset_at"),w.get("expires_at")):
                if reset is not None:
                    if type(reset) is not int:
                        raise ValueError()
                    deadlines.append(reset)
            end = min(deadlines)
            v = w.get("remaining")
            if not number(v) or end <= now:
                continue
            if balance and w["unit"] in ("CNY","USD"):
                rows.append(amount_row(w["unit"], w, end, currency=True))
            elif key == "wb" and w["unit"] == "points":
                rows.append(amount_row("剩余积分", w, end))
            elif w["unit"] == "percent" and v <= 100:
                if key == "agy" and w.get("pool") == "gemini_weekly":
                    label = "每周"
                elif key == "gpt" and type(w.get("window_minutes")) is int and w["window_minutes"] > 0:
                    m = w["window_minutes"]
                    label = f"{m//1440} 天" if not m%1440 else f"{m//60} 小时" if not m%60 else f"{m} 分钟"
                else:
                    continue
                reset=w.get("reset_at") or a.get("reset_at")
                hint = stamp(reset)+" 重置" if reset else ""
                rows.append([label, display(v)+"%", v, hint, end])
        if rows:
            status = ("桌面上报" if desktop else "官方余额" if balance else "Antigravity CLI" if key=="agy" else "Codex CLI" if source else "积分余额") + "  ·  " + stamp(t)
    if key == "wb" and not rows:
        for r in a.get("references", []):
            if r.get("source") != "cc_switch" or r.get("status") not in ("stale","unverified"):
                continue
            t = r.get("observed_at")
            if type(t) is not int or not 0 < t <= now:
                continue
            for w in r.get("quota", []):
                if w.get("unit") == "points" and number(w.get("remaining")):
                    rows.append(amount_row(stamp(t),w,0))
        status = "CC Switch  ·  历史积分" if rows else "暂无积分记录"
    return [status, event, rows]


if __name__ == "__main__":
    path, key, mode = sys.argv[1:]
    args = [path]
    if key == "wb":
        args.append("--cc-references")
    elif mode == "snapshot":
        pass
    elif mode == "manual" and key in ("gpt", "agy"):
        args.append("--refresh-codex" if key == "gpt" else "--refresh-agy")
    elif key in ("gpt","agy"):
        args.append("--ensure-codex" if key=="gpt" else "--ensure-agy")
    elif key=="dsh":
        args.append("--refresh-dsh")
    # The isolated worker already runs in Zhongshu's interpreter.
    # Keep the official script's CLI contract without a second Python startup.
    sys.path.insert(0, os.path.dirname(path))
    sys.argv = args
    timer = threading.Timer(35, os._exit, args=(1,))
    timer.daemon = True
    timer.start()
    with contextlib.redirect_stdout(io.StringIO()) as output:
        runpy.run_path(path, run_name="__main__")
    timer.cancel()
    doc = json.loads(output.getvalue())
    if type(doc.get("version")) is not int or doc["version"] != 1:
        sys.stdout.reconfigure(encoding="utf-8")
        print("暂不支持此版本")
        sys.exit(0)
    title, signal, rows = render(doc, key, int(time.time()))
    agent = next(a for a in doc["agents"] if a["agent"] == key)
    if (not rows and agent.get("quota_status") == "unavailable"
            and not any(agent.get(k) for k in ("account_mismatch","scope_mismatch","cache_error","reason"))):
        print("!retry")
        sys.exit(0)
    sys.stdout.reconfigure(encoding="utf-8")
    print(title)
    print(signal or "—")
    for row in rows[:32]:
        print(*row, sep="\t")
