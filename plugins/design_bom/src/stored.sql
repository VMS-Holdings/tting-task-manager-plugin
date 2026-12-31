PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
INSERT INTO settings VALUES('lang','"ko"');
INSERT INTO settings VALUES('config','{"model":"auto"}');
INSERT INTO settings VALUES('me','"가람"');
INSERT INTO settings VALUES('notify','false');
INSERT INTO settings VALUES('rev','16');
CREATE TABLE counters (key TEXT PRIMARY KEY, n INTEGER NOT NULL) STRICT;
INSERT INTO counters VALUES('400',1);
INSERT INTO counters VALUES('100',1);
INSERT INTO counters VALUES('900',1);
INSERT INTO counters VALUES('700',1);
INSERT INTO counters VALUES('eco',2);
INSERT INTO counters VALUES('lot',1);
CREATE TABLE items (
  id INTEGER PRIMARY KEY, number TEXT NOT NULL UNIQUE, category TEXT NOT NULL, name TEXT NOT NULL, ext TEXT NOT NULL DEFAULT '',
  descr TEXT NOT NULL DEFAULT '', unit TEXT NOT NULL DEFAULT 'ea', weight INTEGER, labels TEXT NOT NULL DEFAULT '[]',
  status TEXT NOT NULL DEFAULT 'design', rev TEXT NOT NULL DEFAULT '', photo TEXT,
  draws INTEGER REFERENCES items(id) ON DELETE SET NULL, draws_rev TEXT, file INTEGER,
  rel INTEGER, changed INTEGER NOT NULL DEFAULT 0, src_plugin TEXT, src_id TEXT,
  sample INTEGER NOT NULL DEFAULT 0, by TEXT NOT NULL DEFAULT 'me', created INTEGER NOT NULL, updated INTEGER NOT NULL, v INTEGER NOT NULL DEFAULT 1
) STRICT;
INSERT INTO items VALUES(1,'400-00001','fastener','볼트','B-4','','ea',100,'["강철"]','prod','A',NULL,NULL,NULL,NULL,1,0,NULL,NULL,0,'me',1798694858423,1798694858469,2);
INSERT INTO items VALUES(2,'100-00001','made','브라켓','BRK-7','구멍 6개','ea',NULL,'[]','prod','A',NULL,NULL,NULL,NULL,2,1,'inventory','7',0,'me',1798694858430,1798694858516,4);
INSERT INTO items VALUES(3,'900-00001','product','카트','','','ea',NULL,'[]','prod','A',NULL,NULL,NULL,NULL,4,0,NULL,NULL,0,'me',1798694858435,1798694858469,3);
INSERT INTO items VALUES(4,'700-00001','doc','브라켓 도면','','','ea',NULL,'[]','prod','A',NULL,2,'A',1,3,0,NULL,NULL,0,'me',1798694858444,1798694858469,3);
CREATE TABLE releases (
  id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, rev TEXT NOT NULL, status TEXT NOT NULL,
  change INTEGER, at INTEGER NOT NULL, day TEXT NOT NULL, snap TEXT NOT NULL,
  starts TEXT, ends TEXT, lot INTEGER, replaced INTEGER NOT NULL DEFAULT 0
) STRICT;
INSERT INTO releases VALUES(1,1,'A','prod',1,1798694858469,'2026-12-31','{"bom":[],"category":"fastener","descr":"","docs":[],"draws":null,"draws_rev":null,"ext":"B-4","file":null,"labels":["강철"],"name":"볼트","number":"400-00001","photo":null,"rev":"A","status":"prod","unit":"ea","weight":100}',NULL,NULL,NULL,0);
INSERT INTO releases VALUES(2,2,'A','prod',1,1798694858469,'2026-12-31','{"bom":[],"category":"made","descr":"","docs":[{"category":"doc","draws":{"id":2,"name":"브라켓","number":"100-00001"},"draws_rev":"A","file":{"ext":"svg","n":1,"name":"a.svg","sha":"d4dc56669143034f31aa309635d4113d9ad76a02b1739da22c965ed2049be9e6","size":6},"item":4,"link":1,"name":"브라켓 도면","number":"700-00001","pin":null,"rel":3,"rev":"A","status":"prod","unit":"ea"}],"draws":null,"draws_rev":null,"ext":"BRK-7","file":null,"labels":[],"name":"브라켓","number":"100-00001","photo":null,"rev":"A","status":"prod","unit":"ea","weight":null}',NULL,NULL,NULL,0);
INSERT INTO releases VALUES(3,4,'A','prod',1,1798694858469,'2026-12-31','{"bom":[],"category":"doc","descr":"","docs":[],"draws":{"id":2,"name":"브라켓","number":"100-00001"},"draws_rev":"A","ext":"","file":{"ext":"svg","n":1,"name":"a.svg","sha":"d4dc56669143034f31aa309635d4113d9ad76a02b1739da22c965ed2049be9e6","size":6},"labels":[],"name":"브라켓 도면","number":"700-00001","photo":null,"rev":"A","status":"prod","unit":"ea","weight":null}',NULL,NULL,NULL,0);
INSERT INTO releases VALUES(4,3,'A','prod',1,1798694858469,'2026-12-31','{"bom":[{"category":"fastener","changed":false,"item":1,"key":1,"name":"볼트","note":"","number":"400-00001","pin":null,"qty":40000,"refs":"R1","rel":1,"rev":"A","seq":"1","status":"prod","unit":"ea"},{"category":"made","changed":false,"item":2,"key":2,"name":"브라켓","note":"메모","number":"100-00001","pin":null,"qty":15000,"refs":"","rel":2,"rev":"A","seq":"2","status":"prod","unit":"ea"}],"category":"product","descr":"","docs":[],"draws":null,"draws_rev":null,"ext":"","file":null,"labels":[],"name":"카트","number":"900-00001","photo":null,"rev":"A","status":"prod","unit":"ea","weight":null}',NULL,NULL,NULL,0);
CREATE TABLE bom (
  id INTEGER PRIMARY KEY, parent INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, child INTEGER NOT NULL REFERENCES items(id),
  qty INTEGER NOT NULL, seq TEXT NOT NULL DEFAULT '', refs TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '',
  pin INTEGER REFERENCES releases(id), pos INTEGER NOT NULL DEFAULT 0
) STRICT;
INSERT INTO bom VALUES(1,3,1,40000,'1','R1','',NULL,1);
INSERT INTO bom VALUES(2,3,2,15000,'2','','메모',NULL,2);
CREATE TABLE links (
  id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, doc INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  pin INTEGER REFERENCES releases(id), pos INTEGER NOT NULL DEFAULT 0, UNIQUE (item, doc)
) STRICT;
INSERT INTO links VALUES(1,2,4,NULL,1);
CREATE TABLE files (
  id INTEGER PRIMARY KEY, doc INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, n INTEGER NOT NULL, name TEXT NOT NULL,
  size INTEGER NOT NULL, sha TEXT NOT NULL, memo TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL, by TEXT NOT NULL, UNIQUE (doc, n)
) STRICT;
INSERT INTO files VALUES(1,4,1,'a.svg',6,'d4dc56669143034f31aa309635d4113d9ad76a02b1739da22c965ed2049be9e6','',1798694858444,'me');
CREATE TABLE history (
  id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, at INTEGER NOT NULL, by TEXT NOT NULL, kind TEXT NOT NULL,
  change INTEGER, rel INTEGER, rev TEXT NOT NULL, status TEXT NOT NULL, changed INTEGER NOT NULL DEFAULT 0, memo TEXT NOT NULL DEFAULT '',
  diffs TEXT NOT NULL DEFAULT '[]', snap TEXT NOT NULL, v INTEGER NOT NULL DEFAULT 1
) STRICT;
INSERT INTO history VALUES(1,1,1798694858423,'me','new',NULL,NULL,'','design',0,'','[]','{"bom":[],"category":"fastener","descr":"","docs":[],"draws":null,"draws_rev":null,"ext":"B-4","file":null,"labels":["강철"],"name":"볼트","number":"400-00001","photo":null,"rev":"","status":"design","unit":"ea","weight":100}',1);
INSERT INTO history VALUES(2,2,1798694858430,'me','new',NULL,NULL,'','design',0,'','[]','{"bom":[],"category":"made","descr":"","docs":[],"draws":null,"draws_rev":null,"ext":"BRK-7","file":null,"labels":[],"name":"브라켓","number":"100-00001","photo":null,"rev":"","status":"design","unit":"ea","weight":null}',1);
INSERT INTO history VALUES(3,3,1798694858435,'me','new',NULL,NULL,'','design',0,'','[]','{"bom":[],"category":"product","descr":"","docs":[],"draws":null,"draws_rev":null,"ext":"","file":null,"labels":[],"name":"카트","number":"900-00001","photo":null,"rev":"","status":"design","unit":"ea","weight":null}',1);
INSERT INTO history VALUES(4,3,1798694858435,'me','edit',NULL,NULL,'','design',0,'','[{"field":"bom:400-00001 볼트","new":"4","old":null},{"field":"bom:100-00001 브라켓","new":"1.5","old":null}]','{"bom":[{"category":"fastener","changed":false,"item":1,"key":1,"name":"볼트","note":"","number":"400-00001","pin":null,"qty":40000,"refs":"R1","rel":null,"rev":"","seq":"1","status":"design","unit":"ea"},{"category":"made","changed":false,"item":2,"key":2,"name":"브라켓","note":"메모","number":"100-00001","pin":null,"qty":15000,"refs":"","rel":null,"rev":"","seq":"2","status":"design","unit":"ea"}],"category":"product","descr":"","docs":[],"draws":null,"draws_rev":null,"ext":"","file":null,"labels":[],"name":"카트","number":"900-00001","photo":null,"rev":"","status":"design","unit":"ea","weight":null}',2);
INSERT INTO history VALUES(5,4,1798694858444,'me','new',NULL,NULL,'','design',0,'','[]','{"bom":[],"category":"doc","descr":"","docs":[],"draws":null,"draws_rev":null,"ext":"","file":null,"labels":[],"name":"브라켓 도면","number":"700-00001","photo":null,"rev":"","status":"design","unit":"ea","weight":null}',1);
INSERT INTO history VALUES(6,4,1798694858444,'me','edit',NULL,NULL,'','design',0,'','[{"field":"draws","new":"100-00001 브라켓","old":null},{"field":"file","new":"a.svg","old":null}]','{"bom":[],"category":"doc","descr":"","docs":[],"draws":{"id":2,"name":"브라켓","number":"100-00001"},"draws_rev":null,"ext":"","file":{"ext":"svg","n":1,"name":"a.svg","sha":"d4dc56669143034f31aa309635d4113d9ad76a02b1739da22c965ed2049be9e6","size":6},"labels":[],"name":"브라켓 도면","number":"700-00001","photo":null,"rev":"","status":"design","unit":"ea","weight":null}',2);
INSERT INTO history VALUES(7,2,1798694858444,'me','edit',NULL,NULL,'','design',0,'','[{"field":"doc:700-00001 브라켓 도면","new":"-","old":null}]','{"bom":[],"category":"made","descr":"","docs":[{"category":"doc","draws":{"id":2,"name":"브라켓","number":"100-00001"},"draws_rev":null,"file":{"ext":"svg","n":1,"name":"a.svg","sha":"d4dc56669143034f31aa309635d4113d9ad76a02b1739da22c965ed2049be9e6","size":6},"item":4,"link":1,"name":"브라켓 도면","number":"700-00001","pin":null,"rel":null,"rev":"","status":"design","unit":"ea"}],"draws":null,"draws_rev":null,"ext":"BRK-7","file":null,"labels":[],"name":"브라켓","number":"100-00001","photo":null,"rev":"","status":"design","unit":"ea","weight":null}',2);
INSERT INTO history VALUES(8,1,1798694858469,'me','release',1,1,'A','prod',0,'첫 양산','[{"field":"rev","new":"A","old":null},{"field":"status","new":"prod","old":"design"}]','{"bom":[],"category":"fastener","descr":"","docs":[],"draws":null,"draws_rev":null,"ext":"B-4","file":null,"labels":["강철"],"name":"볼트","number":"400-00001","photo":null,"rev":"A","status":"prod","unit":"ea","weight":100}',2);
INSERT INTO history VALUES(9,2,1798694858469,'me','release',1,2,'A','prod',0,'첫 양산','[{"field":"rev","new":"A","old":null},{"field":"status","new":"prod","old":"design"},{"field":"doc:700-00001 브라켓 도면","new":"A","old":"-"}]','{"bom":[],"category":"made","descr":"","docs":[{"category":"doc","draws":{"id":2,"name":"브라켓","number":"100-00001"},"draws_rev":"A","file":{"ext":"svg","n":1,"name":"a.svg","sha":"d4dc56669143034f31aa309635d4113d9ad76a02b1739da22c965ed2049be9e6","size":6},"item":4,"link":1,"name":"브라켓 도면","number":"700-00001","pin":null,"rel":3,"rev":"A","status":"prod","unit":"ea"}],"draws":null,"draws_rev":null,"ext":"BRK-7","file":null,"labels":[],"name":"브라켓","number":"100-00001","photo":null,"rev":"A","status":"prod","unit":"ea","weight":null}',3);
INSERT INTO history VALUES(10,4,1798694858469,'me','release',1,3,'A','prod',0,'첫 양산','[{"field":"rev","new":"A","old":null},{"field":"status","new":"prod","old":"design"}]','{"bom":[],"category":"doc","descr":"","docs":[],"draws":{"id":2,"name":"브라켓","number":"100-00001"},"draws_rev":"A","ext":"","file":{"ext":"svg","n":1,"name":"a.svg","sha":"d4dc56669143034f31aa309635d4113d9ad76a02b1739da22c965ed2049be9e6","size":6},"labels":[],"name":"브라켓 도면","number":"700-00001","photo":null,"rev":"A","status":"prod","unit":"ea","weight":null}',3);
INSERT INTO history VALUES(11,3,1798694858469,'me','release',1,4,'A','prod',0,'첫 양산','[{"field":"rev","new":"A","old":null},{"field":"status","new":"prod","old":"design"},{"field":"bom:400-00001 볼트","new":"A","old":"-"},{"field":"bom:100-00001 브라켓","new":"A","old":"-"}]','{"bom":[{"category":"fastener","changed":false,"item":1,"key":1,"name":"볼트","note":"","number":"400-00001","pin":null,"qty":40000,"refs":"R1","rel":1,"rev":"A","seq":"1","status":"prod","unit":"ea"},{"category":"made","changed":false,"item":2,"key":2,"name":"브라켓","note":"메모","number":"100-00001","pin":null,"qty":15000,"refs":"","rel":2,"rev":"A","seq":"2","status":"prod","unit":"ea"}],"category":"product","descr":"","docs":[],"draws":null,"draws_rev":null,"ext":"","file":null,"labels":[],"name":"카트","number":"900-00001","photo":null,"rev":"A","status":"prod","unit":"ea","weight":null}',3);
INSERT INTO history VALUES(12,2,1798694858516,'me','edit',NULL,NULL,'A','prod',1,'','[{"field":"descr","new":"구멍 6개","old":null}]','{"bom":[],"category":"made","descr":"구멍 6개","docs":[{"category":"doc","draws":{"id":2,"name":"브라켓","number":"100-00001"},"draws_rev":"A","file":{"ext":"svg","n":1,"name":"a.svg","sha":"d4dc56669143034f31aa309635d4113d9ad76a02b1739da22c965ed2049be9e6","size":6},"item":4,"link":1,"name":"브라켓 도면","number":"700-00001","pin":null,"rel":3,"rev":"A","status":"prod","unit":"ea"}],"draws":null,"draws_rev":null,"ext":"BRK-7","file":null,"labels":[],"name":"브라켓","number":"100-00001","photo":null,"rev":"A","status":"prod","unit":"ea","weight":null}',4);
CREATE TABLE edits (
  tab TEXT NOT NULL, id INTEGER NOT NULL, v INTEGER NOT NULL, by TEXT NOT NULL, said TEXT NOT NULL, PRIMARY KEY (tab, id, v)
) STRICT;
INSERT INTO edits VALUES('suppliers',1,1,'me','[["name","한빛정밀"],["person","김하늘"],["mail","a@example.com"],["phone",""],["note",""],["ended",""]]');
INSERT INTO edits VALUES('changes',1,1,'me','[["name","첫 양산"],["descr",""],["kind","eco"],["mode","first"],["state","draft"],["start",""],["end",""],["lot",""],["bom:400-00001 볼트","prod A"],["bom:100-00001 브라켓","prod A"],["bom:900-00001 카트","prod A"],["approvers","{ME}, 박서준"],["suppliers","한빛정밀"]]');
INSERT INTO edits VALUES('changes',1,2,'me','[["name","첫 양산"],["descr",""],["kind","eco"],["mode","first"],["state","open"],["start",""],["end",""],["lot",""],["bom:400-00001 볼트","prod A"],["bom:100-00001 브라켓","prod A"],["bom:900-00001 카트","prod A"],["approvers","{ME}, 박서준"],["suppliers","한빛정밀"]]');
INSERT INTO edits VALUES('deliveries',1,1,'me','[["reply_due","2027-01-07"],["message","김하늘님, 안녕하세요.\n\nECO-00001 에 따라 바뀐 도면과 BOM 을 보내드려요. 아래 내용을 확인해 주세요.\n\n400-00001 볼트: 버전 A\n\n100-00001 브라켓: 버전 A\n\n900-00001 카트: 버전 A\n\n지금부터 새 버전으로 만들어 주세요.\n\n도면을 확인하신 뒤 2027-01-07까지 확인했다고 답해 주세요."],["sent","0"],["bom:400-00001 볼트","A"],["bom:100-00001 브라켓","A"],["bom:900-00001 카트","A"]]');
INSERT INTO edits VALUES('changes',1,3,'me','[["name","첫 양산"],["descr",""],["kind","eco"],["mode","first"],["state","closed approved"],["start",""],["end",""],["lot",""],["bom:400-00001 볼트","prod A"],["bom:100-00001 브라켓","prod A"],["bom:900-00001 카트","prod A"],["approvers","{ME} yes, 박서준"],["suppliers","한빛정밀"]]');
INSERT INTO edits VALUES('lots',1,1,'me','[["due","2027-03-01"],["run","10"],["labels","초도"],["note",""],["state","wait"]]');
INSERT INTO edits VALUES('lots',1,2,'me','[["due","2027-03-01"],["run","10"],["labels","초도"],["note",""],["state","run"]]');
INSERT INTO edits VALUES('deliveries',1,2,'me','[["reply_due","2027-01-07"],["message","김하늘님, 안녕하세요.\n\nECO-00001 에 따라 바뀐 도면과 BOM 을 보내드려요. 아래 내용을 확인해 주세요.\n\n400-00001 볼트: 버전 A\n\n100-00001 브라켓: 버전 A\n\n900-00001 카트: 버전 A\n\n지금부터 새 버전으로 만들어 주세요.\n\n도면을 확인하신 뒤 2027-01-07까지 확인했다고 답해 주세요."],["sent","1"],["bom:400-00001 볼트","A"],["bom:100-00001 브라켓","A"],["bom:900-00001 카트","A"]]');
INSERT INTO edits VALUES('deliveries',1,3,'me','[["reply_due","2027-01-07"],["message","김하늘님, 안녕하세요.\n\nECO-00001 에 따라 바뀐 도면과 BOM 을 보내드려요. 아래 내용을 확인해 주세요.\n\n400-00001 볼트: 버전 A\n\n100-00001 브라켓: 버전 A\n\n900-00001 카트: 버전 A\n\n지금부터 새 버전으로 만들어 주세요.\n\n도면을 확인하신 뒤 2027-01-07까지 확인했다고 답해 주세요."],["sent","1"],["bom:400-00001 볼트","A latest"],["bom:100-00001 브라켓","A"],["bom:900-00001 카트","A"]]');
INSERT INTO edits VALUES('changes',2,1,'me','[["name","구멍 변경"],["descr",""],["kind","eco"],["mode","first"],["state","draft"],["start","2027-02-01"],["end","2027-02-05"],["lot","12"],["bom:100-00001 브라켓","prod B"],["approvers","{ME}"],["suppliers",""]]');
CREATE TABLE changes (
  id INTEGER PRIMARY KEY, number TEXT NOT NULL UNIQUE, kind TEXT NOT NULL, name TEXT NOT NULL DEFAULT '', descr TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'draft', result TEXT NOT NULL DEFAULT 'none', mode TEXT NOT NULL DEFAULT 'first',
  by_date INTEGER NOT NULL DEFAULT 0, starts TEXT, ends TEXT, by_lot INTEGER NOT NULL DEFAULT 0, lot INTEGER, override INTEGER NOT NULL DEFAULT 0,
  checks TEXT, checked INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0, by TEXT NOT NULL DEFAULT 'me', created INTEGER NOT NULL, updated INTEGER NOT NULL, closed INTEGER, v INTEGER NOT NULL DEFAULT 1
) STRICT;
INSERT INTO changes VALUES(1,'ECO-00001','eco','첫 양산','','closed','approved','first',0,NULL,NULL,0,NULL,0,'[]',1,0,'me',1798694858453,1798694858469,1798694858469,3);
INSERT INTO changes VALUES(2,'ECO-00002','eco','구멍 변경','','draft','none','first',1,'2027-02-01','2027-02-05',1,12,0,NULL,0,0,'me',1798694858520,1798694858520,NULL,1);
CREATE TABLE change_lines (
  change INTEGER NOT NULL REFERENCES changes(id) ON DELETE CASCADE, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  auto INTEGER NOT NULL DEFAULT 0, next_status TEXT NOT NULL, next_rev TEXT NOT NULL DEFAULT '', own_rev INTEGER NOT NULL DEFAULT 0,
  was_rev TEXT, was_status TEXT, pos INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (change, item)
) STRICT;
INSERT INTO change_lines VALUES(1,1,0,'prod','A',0,'','design',0);
INSERT INTO change_lines VALUES(1,2,0,'prod','A',0,'','design',1);
INSERT INTO change_lines VALUES(1,4,1,'prod','A',0,'','design',2);
INSERT INTO change_lines VALUES(1,3,0,'prod','A',0,'','design',3);
INSERT INTO change_lines VALUES(2,2,0,'prod','B',0,'A','prod',0);
CREATE TABLE approvers (
  change INTEGER NOT NULL REFERENCES changes(id) ON DELETE CASCADE, name TEXT NOT NULL, me INTEGER NOT NULL DEFAULT 0,
  decision TEXT, memo TEXT NOT NULL DEFAULT '', at INTEGER, proxy INTEGER NOT NULL DEFAULT 0, pos INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (change, name)
) STRICT;
INSERT INTO approvers VALUES(1,'',1,'yes','좋아요',1798694858469,0,0);
INSERT INTO approvers VALUES(1,'박서준',0,NULL,'',NULL,0,1);
INSERT INTO approvers VALUES(2,'',1,NULL,'',NULL,0,0);
CREATE TABLE change_files (id INTEGER PRIMARY KEY, change INTEGER NOT NULL REFERENCES changes(id) ON DELETE CASCADE, name TEXT NOT NULL, size INTEGER NOT NULL, sha TEXT NOT NULL) STRICT;
CREATE TABLE log (
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, by TEXT NOT NULL, what TEXT NOT NULL, change INTEGER REFERENCES changes(id) ON DELETE CASCADE,
  item INTEGER REFERENCES items(id) ON DELETE CASCADE, lot INTEGER, delivery INTEGER, name TEXT NOT NULL DEFAULT '', number TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
INSERT INTO log VALUES(1,1798694858423,'me','item_new',NULL,1,NULL,NULL,'볼트','','',0);
INSERT INTO log VALUES(2,1798694858430,'me','item_new',NULL,2,NULL,NULL,'브라켓','','',0);
INSERT INTO log VALUES(3,1798694858435,'me','item_new',NULL,3,NULL,NULL,'카트','','',0);
INSERT INTO log VALUES(4,1798694858444,'me','item_new',NULL,4,NULL,NULL,'브라켓 도면','','',0);
INSERT INTO log VALUES(5,1798694858444,'me','item_edit',NULL,2,NULL,NULL,'브라켓','','',0);
INSERT INTO log VALUES(6,1798694858453,'me','change_new',1,NULL,NULL,NULL,'첫 양산','ECO-00001','',0);
INSERT INTO log VALUES(7,1798694858460,'me','change_open',1,NULL,NULL,NULL,'첫 양산','ECO-00001','',0);
INSERT INTO log VALUES(8,1798694858469,'me','vote_yes',1,NULL,NULL,NULL,'가람','ECO-00001','좋아요',0);
INSERT INTO log VALUES(9,1798694858469,'me','change_yes',1,NULL,NULL,NULL,'첫 양산','ECO-00001','',0);
INSERT INTO log VALUES(10,1798694858483,'me','lot_new',NULL,3,1,NULL,'카트','LOT-00001','',0);
INSERT INTO log VALUES(11,1798694858498,'me','sent',NULL,NULL,NULL,1,'한빛정밀','볼트 A +2','',0);
INSERT INTO log VALUES(12,1798694858507,'me','confirmed',NULL,1,NULL,1,'한빛정밀','볼트 A','확인했습니다',0);
INSERT INTO log VALUES(13,1798694858516,'me','item_edit',NULL,2,NULL,NULL,'브라켓','A','',0);
INSERT INTO log VALUES(14,1798694858520,'me','change_new',2,NULL,NULL,NULL,'구멍 변경','ECO-00002','',0);
CREATE TABLE lots (
  id INTEGER PRIMARY KEY, n INTEGER NOT NULL UNIQUE, item INTEGER NOT NULL REFERENCES items(id), rel INTEGER NOT NULL REFERENCES releases(id),
  qty INTEGER NOT NULL, due TEXT NOT NULL, labels TEXT NOT NULL DEFAULT '[]', note TEXT NOT NULL DEFAULT '', state TEXT NOT NULL DEFAULT 'wait',
  sample INTEGER NOT NULL DEFAULT 0, by TEXT NOT NULL DEFAULT 'me', created INTEGER NOT NULL, updated INTEGER NOT NULL, v INTEGER NOT NULL DEFAULT 1
) STRICT;
INSERT INTO lots VALUES(1,1,3,4,10,'2027-03-01','["초도"]','','run',0,'me',1798694858483,1798694858488,2);
CREATE TABLE lot_rows (
  lot INTEGER NOT NULL REFERENCES lots(id) ON DELETE CASCADE, item INTEGER NOT NULL REFERENCES items(id), rel INTEGER NOT NULL REFERENCES releases(id),
  per TEXT NOT NULL, qty TEXT NOT NULL, manual INTEGER NOT NULL DEFAULT 0, pos INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (lot, item, rel)
) STRICT;
INSERT INTO lot_rows VALUES(1,1,1,'4','40',0,0);
INSERT INTO lot_rows VALUES(1,2,2,'1.5','15',0,1);
CREATE TABLE suppliers (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, person TEXT NOT NULL DEFAULT '', mail TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '', ended INTEGER NOT NULL DEFAULT 0, sample INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, v INTEGER NOT NULL DEFAULT 1
) STRICT;
INSERT INTO suppliers VALUES(1,'한빛정밀','김하늘','a@example.com','','',0,0,1798694858449,1);
CREATE TABLE change_suppliers (
  change INTEGER NOT NULL REFERENCES changes(id) ON DELETE CASCADE, supplier INTEGER NOT NULL REFERENCES suppliers(id) ON DELETE CASCADE, PRIMARY KEY (change, supplier)
) STRICT;
INSERT INTO change_suppliers VALUES(1,1);
CREATE TABLE deliveries (
  id INTEGER PRIMARY KEY, supplier INTEGER NOT NULL REFERENCES suppliers(id), change INTEGER REFERENCES changes(id) ON DELETE SET NULL,
  message TEXT NOT NULL DEFAULT '', reply_due TEXT, sample INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, v INTEGER NOT NULL DEFAULT 1
) STRICT;
INSERT INTO deliveries VALUES(1,1,1,unistr('김하늘님, 안녕하세요.\u000a\u000aECO-00001 에 따라 바뀐 도면과 BOM 을 보내드려요. 아래 내용을 확인해 주세요.\u000a\u000a400-00001 볼트: 버전 A\u000a\u000a100-00001 브라켓: 버전 A\u000a\u000a900-00001 카트: 버전 A\u000a\u000a지금부터 새 버전으로 만들어 주세요.\u000a\u000a도면을 확인하신 뒤 2027-01-07까지 확인했다고 답해 주세요.'),'2027-01-07',0,1798694858469,3);
CREATE TABLE delivery_lines (
  id INTEGER PRIMARY KEY, delivery INTEGER NOT NULL REFERENCES deliveries(id) ON DELETE CASCADE, item INTEGER NOT NULL REFERENCES items(id),
  rel INTEGER NOT NULL REFERENCES releases(id), UNIQUE (delivery, item)
) STRICT;
INSERT INTO delivery_lines VALUES(1,1,1,1);
INSERT INTO delivery_lines VALUES(2,1,2,2);
INSERT INTO delivery_lines VALUES(3,1,3,4);
CREATE TABLE sends (id INTEGER PRIMARY KEY, delivery INTEGER NOT NULL REFERENCES deliveries(id) ON DELETE CASCADE, day TEXT NOT NULL, how TEXT NOT NULL, at INTEGER NOT NULL) STRICT;
INSERT INTO sends VALUES(1,1,'2026-12-31','mail',1798694858498);
CREATE TABLE acks (
  id INTEGER PRIMARY KEY, line INTEGER NOT NULL REFERENCES delivery_lines(id) ON DELETE CASCADE, kind TEXT NOT NULL, day TEXT NOT NULL, time TEXT,
  person TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL, undone INTEGER
) STRICT;
INSERT INTO acks VALUES(1,1,'confirmed','2026-12-31',NULL,'김하늘','확인했습니다',1798694858507,NULL);
CREATE TABLE stopped (supplier INTEGER NOT NULL REFERENCES suppliers(id) ON DELETE CASCADE, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, PRIMARY KEY (supplier, item)) STRICT;
INSERT INTO stopped VALUES(1,1);
CREATE TABLE notified (key TEXT PRIMARY KEY) STRICT;
CREATE UNIQUE INDEX items_ext ON items (lower(trim(ext))) WHERE trim(ext) <> '';
CREATE INDEX releases_item ON releases (item, id);
CREATE INDEX bom_parent ON bom (parent, pos);
CREATE INDEX bom_child ON bom (child);
CREATE INDEX history_item ON history (item, id);
CREATE INDEX change_lines_item ON change_lines (item);
CREATE INDEX log_change ON log (change);
CREATE INDEX lots_item ON lots (item);
CREATE INDEX lot_rows_item ON lot_rows (item);
CREATE INDEX delivery_lines_item ON delivery_lines (item);
CREATE INDEX links_doc ON links (doc);
CREATE INDEX sends_delivery ON sends (delivery);
CREATE INDEX acks_line ON acks (line);
COMMIT;
