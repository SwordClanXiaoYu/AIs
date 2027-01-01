"""Synthetic Zhongshu v1 fixtures. Run with python -B tests/quota_test.py."""
import runpy
import unittest
from pathlib import Path

module = runpy.run_path(str(Path(__file__).parents[1]/"src"/"quota_view.py"))
render = module["render"]


def view(key="gpt", now=200, **fields):
    a = dict(agent=key, source="codex_cli", scope="cli_only", observed_at=100,
             quota_status="cached", quota=[dict(unit="percent", remaining=0, window_minutes=300)])
    a.update(fields)
    return render(dict(version=1, agents=[a]), key, now)


class View(unittest.TestCase):
    def test_zero(self):
        self.assertEqual(view()[2], [["5 小时", "0%", 0, "", 400]])

    def test_expiration_is_absolute(self):
        self.assertEqual(view(now=399)[2], view()[2])
        self.assertFalse(view(now=400)[2])
        for kw in (dict(expires_at=200),dict(reset_at=198),dict(observed_at=None),
                   dict(observed_at=201),dict(cache_error=True),dict(account_mismatch=True),
                   dict(source="wrong"),dict(scope="unknown"),dict(quota_status="not_requested")):
            self.assertFalse(view(**kw)[2])

    def test_independent(self):
        rows = [dict(unit="percent",remaining=50,window_minutes=300,reset_at=200),
                dict(unit="percent",remaining=12.5,window_minutes=10080,reset_at=800)]
        self.assertEqual(view(quota=rows)[2], [["7 天","12.5%",12.5,module["stamp"](800)+" 重置",400]])

    def test_bar(self):
        bar = module["amount_bar"]
        self.assertEqual(bar(1200, 3000),40)
        self.assertEqual(bar(1200, None),60)
        self.assertEqual(bar(0, 0),0)

    def test_estimated_scale_is_distinct(self):
        row=module["amount_row"]
        self.assertEqual(row("points",dict(remaining=10,limit=50),0)[2:4],[20,""])
        self.assertEqual(row("points",dict(remaining=10),0)[2:4],[10,"~"])

    def test_points(self):
        terms = dict(source="verified",resource_kind="points",quota=[dict(unit="points",remaining=1240)])
        self.assertEqual(view("wb",**terms)[2][0][1],"1,240 分")
        ref = dict(source="cc_switch",status="stale",observed_at=110,quota=terms["quota"])
        title,_,rows=view("wb",quota=None,references=[ref])
        self.assertEqual(title,"CC Switch  ·  历史积分")
        self.assertEqual(rows[0][1],"1,240 分")

    def test_signal_not_balance(self):
        status,event,rows = view("agy",source="agy_cli",quota=None,signal="recent",event="done",event_at=150)
        self.assertTrue(event)
        self.assertFalse(rows)
        self.assertNotIn("0%",status)

    def test_source_labels(self):
        title,_,rows=view(source="codex_desktop",scope="desktop_event")
        self.assertIn("桌面上报",title)
        self.assertTrue(rows)
        self.assertFalse(view(source="codex_desktop",scope="cli_only")[2])
        title,_,rows=view("dsh",source="deepseek_official",scope="explicit_api",resource_kind="balance",quota=[dict(unit="CNY",remaining=12.35)])
        self.assertEqual(rows[0][1],"12.35")
        self.assertFalse(view("dsh",source="other",scope="explicit_api",resource_kind="balance",quota=[dict(unit="CNY",remaining=3)])[2])

    def test_wallet_relative_bars(self):
        opts = dict(source="deepseek_official",scope="explicit_api",resource_kind="balance")
        quota = [dict(unit="CNY", remaining=12.35, paid_balance=10, bonus_balance=2.35),
                 dict(unit="USD", remaining=0.25)]
        rows = view("dsh", **opts, quota=quota)[2]
        self.assertEqual(rows, [["CNY", "12.35", 61.75, "~", 400],
                                ["USD", "0.25", 25, "~", 400]])
        quota = [dict(unit="CNY", remaining=0),dict(unit="USD", remaining=2,limit=10)]
        rows = view("dsh", **opts, quota=quota)[2]
        self.assertEqual(rows, [["CNY", "0", 0, "~", 400],
                                ["USD", "2", 20, "", 400]])
        self.assertFalse(view("dsh", **opts, quota=[], reason="no_authorized_key")[2])

    def test_version(self):
        with self.assertRaises(ValueError):
            render(dict(version=2),"gpt",200)


if __name__=="__main__":
    unittest.main()
