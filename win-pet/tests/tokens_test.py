"""No live usage data required."""
import sqlite3
import unittest
from pathlib import Path

SQL = (Path(__file__).parents[1] / "src" / "tokens.sql").read_text(encoding="utf8")


class Tokens(unittest.TestCase):
    def test_normalize(self):
        db = sqlite3.connect(":memory:")
        db.execute("""create table proxy_request_logs(app_type, created_at integer,
        input_tokens, output_tokens, cache_read_tokens,cache_creation_tokens,
        input_token_semantics,status_code,error_message)""")
        start, end = db.execute("""select unixepoch('now','localtime','start of day','utc'),
          unixepoch('now','localtime','start of day','+1 day','utc')""").fetchone()
        for kind, raw in enumerate([110,120,20]):
            for t in (start-1,start,(end-1)*1000,end*1000,end):
                db.execute("insert into proxy_request_logs values(?,?,?,?,?,?,?,?,?)",
                           (str(kind),t,raw,30,90,10,kind,200,None))
        rows = db.execute(SQL).fetchall()
        self.assertEqual(len(rows),3)
        for _,count,inp,out,errors in rows:
            self.assertEqual((count,inp,out,errors),(2,240,60,0))
        db.close()


if __name__ == "__main__":
    unittest.main()
