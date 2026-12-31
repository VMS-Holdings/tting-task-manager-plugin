//! Made-up ships, parts and cases to look around with. Their days are counted from the day they are put in.
use crate::books::cases::{self, QUOTE, REQUEST};
use crate::books::cx::{Cx, Row};
use crate::books::stock::{Move, move_by};
use crate::books::{clock, deliveries, lines, orders};
use crate::num;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::serde_json::{Value, json};

/// The documents of the made-up cases, with those people made from them since.
const DOCUMENTS: &str = "SELECT (SELECT count(*) FROM requests WHERE case_id IN (SELECT id FROM cases WHERE sample = 1))
    + (SELECT count(*) FROM quote_requests WHERE case_id IN (SELECT id FROM cases WHERE sample = 1))
    + (SELECT count(*) FROM orders WHERE case_id IN (SELECT id FROM cases WHERE sample = 1))
    + (SELECT count(*) FROM deliveries WHERE order_id IN (SELECT id FROM orders WHERE case_id IN (SELECT id FROM cases WHERE sample = 1)))";
/// The last move of the examples themselves. Those after it were written by people.
const LAST_MOVE: &str = "sample_move";
/// A document of somebody's own names the part `p`.
const PART_KEPT: &str = "(EXISTS (SELECT 1 FROM request_lines l JOIN requests d ON d.id = l.request_id JOIN cases k ON k.id = d.case_id
        WHERE l.part_id = p.id AND k.sample = 0)
    OR EXISTS (SELECT 1 FROM quote_request_lines l JOIN quote_requests d ON d.id = l.quote_request_id JOIN cases k ON k.id = d.case_id
        WHERE l.part_id = p.id AND k.sample = 0)
    OR EXISTS (SELECT 1 FROM order_lines l JOIN orders d ON d.id = l.order_id JOIN cases k ON k.id = d.case_id
        WHERE l.part_id = p.id AND k.sample = 0))";

/// How many made-up documents there are, or things when only those are left.
pub fn documents(cx: &Cx) -> Out<i64> {
    let n = cx.count(DOCUMENTS, [])?;
    if n > 0 {
        return Ok(n);
    }
    cx.count(
        "SELECT (SELECT count(*) FROM ships WHERE sample = 1) + (SELECT count(*) FROM parts WHERE sample = 1)
            + (SELECT count(*) FROM suppliers WHERE sample = 1)",
        [],
    )
}

pub fn count(cx: &Cx) -> Rpc {
    let last = db::setting(cx.c, LAST_MOVE)?.as_i64().unwrap_or(0);
    let sql = format!(
        "SELECT count(*) FROM moves m JOIN parts p ON p.id = m.part_id WHERE p.sample = 1 AND m.id > ?1 AND NOT {PART_KEPT}"
    );
    Ok(json!({ "documents": documents(cx)?, "moves": cx.count(&sql, [last])? }))
}

// ---------- putting in ----------

/// Key of the name, number, its kind, key of the gear, unit, class, weight, least, most, hazardous.
type Part = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    i64,
    i64,
    bool,
);
const PARTS: &[Part] = &[
    (
        "nozzle", "FN-2208", "maker", "engine", "EA", "spare", "critical", 4, 8, false,
    ),
    (
        "gasket", "HG-0417", "maker", "engine", "SET", "spare", "normal", 4, 10, false,
    ),
    (
        "fuel_filter",
        "FF-1130",
        "maker",
        "fuel",
        "EA",
        "consumable",
        "normal",
        10,
        30,
        false,
    ),
    (
        "seal",
        "WS-3301",
        "maker",
        "pump",
        "EA",
        "spare",
        "essential",
        2,
        6,
        false,
    ),
    (
        "oil_filter",
        "LF-0921",
        "maker",
        "engine",
        "EA",
        "consumable",
        "normal",
        6,
        12,
        false,
    ),
    (
        "hook",
        "HK-1908",
        "own",
        "deck",
        "EA",
        "equipment",
        "normal",
        8,
        16,
        false,
    ),
    (
        "light",
        "SL-0330",
        "own",
        "deck",
        "EA",
        "equipment",
        "essential",
        2,
        4,
        false,
    ),
    (
        "paint",
        "PT-2501",
        "own",
        "deck",
        "LTR",
        "consumable",
        "normal",
        10,
        40,
        true,
    ),
    (
        "brush",
        "BR-5101",
        "own",
        "deck",
        "EA",
        "consumable",
        "normal",
        5,
        20,
        false,
    ),
    (
        "valve",
        "AV-7702",
        "maker",
        "compressor",
        "EA",
        "spare",
        "normal",
        2,
        6,
        false,
    ),
    (
        "belt",
        "BT-4410",
        "maker",
        "compressor",
        "EA",
        "spare",
        "normal",
        2,
        5,
        false,
    ),
    (
        "bearing", "RB-6308", "maker", "pump", "EA", "spare", "normal", 2, 6, false,
    ),
    (
        "gloves",
        "GL-1901",
        "own",
        "deck",
        "PR",
        "consumable",
        "normal",
        20,
        60,
        false,
    ),
    (
        "oil",
        "LO-4001",
        "own",
        "engine",
        "LTR",
        "consumable",
        "normal",
        100,
        400,
        false,
    ),
];
/// What lies on the ships at first: the part, the ship, the place, how many.
const FIRST: &[(&str, usize, usize, i64)] = &[
    ("nozzle", 0, 0, 2),
    ("gasket", 0, 0, 4),
    ("fuel_filter", 0, 0, 6),
    ("seal", 0, 0, 1),
    ("paint", 0, 1, 18),
    ("brush", 0, 1, 14),
    ("valve", 0, 0, 4),
    ("belt", 0, 0, 3),
    ("bearing", 0, 0, 2),
    ("gloves", 0, 1, 32),
    ("oil", 0, 0, 260),
    ("nozzle", 1, 0, 5),
    ("oil_filter", 1, 0, 2),
    ("hook", 1, 0, 3),
    ("light", 1, 0, 2),
    ("gloves", 1, 0, 24),
];

struct Load<'a> {
    cx: &'a Cx<'a>,
    ships: Vec<i64>,
    places: Vec<Vec<i64>>,
    suppliers: Vec<i64>,
}

impl Load<'_> {
    fn t(&self, key: &str) -> String {
        self.cx.t(&format!("sample.{key}"))
    }

    fn day(&self, from_today: i64) -> String {
        clock::plus(self.cx.today, from_today).to_string()
    }

    /// The name, with a number after it when somebody has one like it.
    fn free_name(&self, table: &str, name: &str) -> Out<String> {
        let taken = |name: &str| {
            self.cx.count(
                &format!("SELECT count(*) FROM {table} WHERE name = ?1"),
                [name],
            )
        };
        let mut out = name.to_string();
        let mut n = 1;
        while taken(&out)? > 0 {
            n += 1;
            out = format!("{name} {n}");
        }
        Ok(out)
    }

    fn part(&self, key: &str) -> Out<Row> {
        let at = PARTS.iter().find(|p| p.0 == key).map_or("", |p| p.1);
        Ok(self
            .cx
            .rows("SELECT * FROM parts WHERE sample = 1 AND number = ?1", [at])?
            .pop()
            .unwrap_or_default())
    }

    fn things(&mut self) -> Out<()> {
        let cx = self.cx;
        for (key, imo, places) in [
            ("ship_a", "9000001", &["store", "deck_store"][..]),
            ("ship_b", "9000002", &["store"][..]),
        ] {
            let name = self.free_name("ships", &self.t(key))?;
            let ship = cx.insert(
                "ships",
                &Row::of(json!({ "name": name, "imo": imo, "sample": 1 })),
            )?;
            let own = places.iter().map(|p| {
                cx.insert(
                    "places",
                    &Row::of(json!({ "ship_id": ship, "name": self.t(&format!("place.{p}")) })),
                )
            });
            let own = own.collect::<Out<_>>()?;
            self.places.push(own);
            self.ships.push(ship);
        }
        for (key, currency) in [("a", "KRW"), ("b", "USD"), ("c", "KRW")] {
            let name = self.free_name("suppliers", &self.t(&format!("supplier.{key}")))?;
            let row = json!({ "name": name, "contact": self.t(&format!("contact.{key}")), "email": format!("sales-{key}@example.com"),
                "currency": currency, "sample": 1 });
            self.suppliers.push(cx.insert("suppliers", &Row::of(row))?);
        }
        for (supplier, stars, reason) in [(0, 5, "rating_a"), (0, 4, ""), (2, 4, "rating_c")] {
            let reason = if reason.is_empty() {
                String::new()
            } else {
                self.t(reason)
            };
            let row = json!({ "supplier_id": self.suppliers[supplier], "stars": stars, "reason": reason, "date": self.day(-48) });
            cx.insert("ratings", &Row::of(row))?;
        }
        for (key, number, kind, gear, unit, class, weight, min, max, hazard) in PARTS {
            let maker = if *kind == "maker" {
                self.t("maker")
            } else {
                String::new()
            };
            let row = json!({ "name": self.t(&format!("part.{key}")), "number": number, "number_kind": kind, "maker": maker,
                "gear": self.t(&format!("gear.{gear}")), "unit": unit, "class": class, "weight": weight, "min": min * num::ONE_QTY,
                "max": max * num::ONE_QTY, "lead_days": 14, "hazard": i64::from(*hazard), "sample": 1 });
            cx.insert("parts", &Row::of(row))?;
        }
        for (key, ship, place, qty) in FIRST {
            let part = self.part(key)?.n("id");
            self.moved(part, *ship, *qty, "first", -120)?;
            let sql = "UPDATE stock SET place_id = ?3 WHERE part_id = ?1 AND ship_id = ?2";
            cx.run(sql, (part, self.ships[*ship], self.places[*ship][*place]))?;
        }
        Ok(())
    }

    fn moved(&self, part: i64, ship: usize, n: i64, kind: &str, on: i64) -> Out<()> {
        let used_for = if kind == "use" {
            self.t("used_for")
        } else {
            String::new()
        };
        let (ship, date) = (self.ships[ship], self.day(on));
        let delta = n * num::ONE_QTY;
        move_by(
            self.cx,
            &Move {
                part,
                ship,
                delta,
                kind,
                date: &date,
                used_for: &used_for,
                reason: "",
                order: None,
                delivery_line: None,
            },
        )?;
        Ok(())
    }

    /// Lines of a document: the part and how many.
    fn lines(&self, of: &[(&str, i64)]) -> Out<Vec<Row>> {
        let one = |(key, n): &(&str, i64)| {
            let mut row = self.part(key)?.only(lines::COLUMNS);
            let part = self.part(key)?.v("id");
            row.put("part_id", part);
            row.put("memo", "");
            row.put("qty", n * num::ONE_QTY);
            Ok(row)
        };
        of.iter().map(one).collect()
    }

    /// Lines that come from those of another document.
    fn from(&self, table: &lines::Table, doc: i64, column: &str) -> Out<Vec<Row>> {
        let rows = lines::of(self.cx, table, doc)?;
        let one = |r: &Row| {
            let mut row = r.only(lines::COLUMNS);
            row.put(column, r.v("id"));
            row
        };
        Ok(rows.iter().map(one).collect())
    }

    /// A case with its request. The request is approved the day after `on`, or waits since then.
    fn request(
        &self,
        ship: usize,
        title: &str,
        on: i64,
        of: &[(&str, i64)],
        waits: bool,
        more: Value,
    ) -> Out<(i64, i64)> {
        let cx = self.cx;
        let case = cases::new(cx, self.ships[ship], true)?;
        let mut row = Row::of(more);
        for (key, v) in [
            ("title", self.t(title)),
            ("requester", self.t("requester")),
            ("date", self.day(on)),
            ("reason", self.t(&format!("{title}_why"))),
        ] {
            row.put(key, v);
        }
        if waits {
            row.put("state", "waiting");
            row.put("waiting_since", self.day(on));
        } else {
            row.put("state", "approved");
            row.put("approved_by", self.t("approver"));
            row.put("approved_on", self.day(on + 1));
        }
        row.put("case_id", case);
        row.put("number", cases::number(cx, REQUEST, case)?);
        row.put("sample", 1);
        let request = cx.insert("requests", &row)?;
        lines::write(cx, &lines::REQUEST, request, &self.lines(of)?)?;
        Ok((case, request))
    }

    fn quote_request(
        &self,
        case: i64,
        request: i64,
        title: &str,
        on: i64,
        state: &str,
        more: Value,
    ) -> Out<i64> {
        let cx = self.cx;
        let mut row = Row::of(more);
        row.put("case_id", case);
        row.put("request_id", request);
        row.put("number", cases::number(cx, QUOTE, case)?);
        row.put("title", self.t(title));
        row.put("date", self.day(on));
        row.put("sent_on", self.day(on));
        row.put("state", state);
        row.put("base", "KRW");
        row.put("sample", 1);
        let doc = cx.insert("quote_requests", &row)?;
        lines::write(
            cx,
            &lines::QUOTE,
            doc,
            &self.from(&lines::REQUEST, request, "request_line_id")?,
        )?;
        Ok(doc)
    }

    /// The quote of a supplier: the price of each line, None for one it does not have. Gives the supplier's place in the request.
    fn quote(
        &self,
        doc: i64,
        supplier: usize,
        state: &str,
        (on, days): (i64, i64),
        prices: &[Option<&str>],
        head: Value,
    ) -> Out<i64> {
        let cx = self.cx;
        let asked = json!({ "quote_request_id": doc, "supplier_id": self.suppliers[supplier], "seq": supplier + 1, "state": state, "state_on": self.day(on) });
        let asked = cx.insert("asked", &Row::of(asked))?;
        let mut row = Row::of(head);
        row.put("asked_id", asked);
        row.put("date", self.day(on));
        let quote = cx.insert("quotes", &row)?;
        for (l, price) in lines::of(cx, &lines::QUOTE, doc)?.iter().zip(prices) {
            let price = price.and_then(|p| num::parse(p, num::PRICE));
            let declined = if price.is_none() { "no_stock" } else { "" };
            let row = json!({ "quote_id": quote, "line_id": l.v("id"), "price": price, "qty": l.v("qty"), "unit": l.v("unit"),
                "days": price.map(|_| days), "quality": if price.is_none() { "unknown" } else { "genuine" }, "declined": declined });
            cx.insert("quote_lines", &Row::of(row))?;
        }
        Ok(asked)
    }

    fn order(
        &self,
        (case, request): (i64, i64),
        supplier: usize,
        title: &str,
        (on, due): (i64, i64),
        prices: &[&str],
        more: Value,
    ) -> Out<i64> {
        let mut row = Row::of(more);
        for (key, v) in [
            ("title", self.t(title)),
            ("payment", self.t("payment")),
            ("contact", self.t("requester")),
            ("date", self.day(on)),
        ] {
            row.put(key, v);
        }
        for (key, v) in [
            ("due", self.day(due)),
            ("sent_on", self.day(on)),
            ("answered_on", self.day(on + 1)),
        ] {
            row.put(key, v);
        }
        row.put("supplier_id", self.suppliers[supplier]);
        row.put("request_id", request);
        row.put("lead_days", due - on);
        row.put("state", "confirmed");
        row.put("currency", "KRW");
        row.put("base", "KRW");
        let mut rows = self.from(&lines::REQUEST, request, "request_line_id")?;
        for (row, price) in rows.iter_mut().zip(prices) {
            row.put("price", num::parse(price, num::PRICE));
            row.put("quality", "genuine");
        }
        orders::insert(self.cx, case, None, row, &rows)
    }

    /// A delivery of so many of each line.
    fn delivery(&self, order: i64, on: i64, place: i64, came: &[i64], confirm: bool) -> Out<()> {
        let cx = self.cx;
        let rows = lines::of(cx, &lines::ORDER, order)?;
        let rows: Vec<Value> = rows
            .iter()
            .zip(came)
            .map(|(l, n)| json!({ "order_line_id": l.v("id"), "received": n, "to_stock": true, "place_id": place }))
            .collect();
        let made = deliveries::save(
            cx,
            &json!({ "order_id": order, "fields": { "date": self.day(on) }, "lines": rows }),
        )?;
        if confirm {
            deliveries::confirm(cx, &json!({ "id": made["id"] }))?;
            cx.run(
                "UPDATE deliveries SET confirmed_on = date WHERE id = ?1",
                [made["id"].as_i64()],
            )?;
        }
        Ok(())
    }

    fn progress(&self, order: i64, on: i64, kind: &str, note: &str) -> Out<()> {
        let row = json!({ "order_id": order, "date": self.day(on), "kind": kind, "note": self.t(note), "at": plugin_kit::now_ms() });
        self.cx.insert("progress", &Row::of(row))?;
        Ok(())
    }

    /// Everything came and the case is closed, so that there are prices of the past.
    fn finished(&self) -> Out<()> {
        let of = [("nozzle", 3), ("fuel_filter", 10)];
        let (case, request) = self.request(
            0,
            "title_old",
            -70,
            &of,
            false,
            json!({ "class": "spare", "needed": self.day(-45) }),
        )?;
        let doc = self.quote_request(
            case,
            request,
            "title_old",
            -68,
            "done",
            json!({ "reply_by": self.day(-64) }),
        )?;
        let krw = json!({ "currency": "KRW", "freight": 30_000 });
        self.quote(
            doc,
            0,
            "lost",
            (-65, 14),
            &[Some("181000"), Some("27500")],
            krw.clone(),
        )?;
        let asked = self.quote(
            doc,
            2,
            "quoted",
            (-66, 12),
            &[Some("172000"), Some("26000")],
            krw,
        )?;
        let more = json!({ "quote_request_id": doc, "asked_id": asked, "freight": 30_000 });
        let order = self.order(
            (case, request),
            2,
            "title_old",
            (-62, -50),
            &["172000", "26000"],
            more,
        )?;
        self.cx.run(
            "UPDATE order_lines SET quote_line_id = (SELECT q.id FROM quote_lines q JOIN quotes u ON u.id = q.quote_id
                JOIN quote_request_lines r ON r.id = q.line_id WHERE u.asked_id = ?2 AND r.request_line_id = order_lines.request_line_id)
            WHERE order_id = ?1",
            (order, asked),
        )?;
        self.delivery(order, -51, self.places[0][0], &[3, 10], true)?;
        self.cx.run(
            "UPDATE cases SET closed_on = ?2 WHERE id = ?1",
            (case, self.day(-49)),
        )?;
        self.moved(self.part("nozzle")?.n("id"), 0, -4, "use", -20)?;
        self.moved(self.part("fuel_filter")?.n("id"), 0, -12, "use", -18)?;
        self.moved(self.part("seal")?.n("id"), 0, -1, "use", -15)
    }

    /// Three days late.
    fn late(&self) -> Out<()> {
        let (case, request) = self.request(
            0,
            "title_late",
            -15,
            &[("seal", 4)],
            false,
            json!({ "class": "spare", "needed": self.day(2) }),
        )?;
        let port = json!({ "port": self.t("port"), "address": self.t("address") });
        let order = self.order(
            (case, request),
            0,
            "title_late",
            (-13, -3),
            &["102000"],
            port,
        )?;
        self.progress(order, -5, "making_delay", "note_late")
    }

    /// Six of ten came, two more wait to be counted.
    fn partly(&self) -> Out<()> {
        let (case, request) = self.request(
            1,
            "title_partly",
            -22,
            &[("oil_filter", 10)],
            false,
            json!({ "class": "consumable" }),
        )?;
        let port = json!({ "port": self.t("port"), "eta": self.day(-1), "etd": self.day(5) });
        let order = self.order(
            (case, request),
            2,
            "title_partly",
            (-20, 4),
            &["26000"],
            port,
        )?;
        self.delivery(order, -8, self.places[1][0], &[6], true)?;
        self.progress(order, -2, "shipped", "note_partly")?;
        self.delivery(order, 0, self.places[1][0], &[2], false)
    }

    /// Three quotes to compare. The prices are those of the calculation examples, in won whatever the base currency is.
    fn comparison(&self) -> Out<()> {
        let cx = self.cx;
        let of = [("nozzle", 4), ("gasket", 6), ("fuel_filter", 20)];
        let (case, request) = self.request(
            0,
            "title_compare",
            -11,
            &of,
            false,
            json!({ "class": "spare", "needed": self.day(14) }),
        )?;
        let more = json!({ "reply_by": self.day(-2), "needed": self.day(14), "port": self.t("port"), "eta": self.day(12), "etd": self.day(15), "terms": "DAP",
            "terms_place": self.t("terms_place") });
        let doc = self.quote_request(case, request, "title_compare", -9, "sent", more)?;
        let rate = json!({ "quote_request_id": doc, "currency": "USD", "rate": 1400 * num::ONE, "date": cx.day, "by_hand": 1 });
        cx.insert("rates", &Row::of(rate))?;
        let a = json!({ "currency": "KRW", "number": "GR-0412", "freight": 60_000, "valid_until": self.day(20), "payment": self.t("payment") });
        self.quote(
            doc,
            0,
            "quoted",
            (-6, 7),
            &[Some("185000"), Some("92000"), Some("28000")],
            a,
        )?;
        let b = json!({ "currency": "USD", "number": "MW-1187", "freight": 9_000 });
        self.quote(
            doc,
            1,
            "quoted",
            (-5, 12),
            &[Some("128"), Some("71.5"), Some("19.8")],
            b,
        )?;
        let c = json!({ "currency": "KRW", "number": "Q-7781", "freight": 30_000, "discount_pct": 3 * num::PCT_ONE, "valid_until": self.day(15),
            "payment": self.t("payment"), "source": self.t("quote_text") });
        self.quote(
            doc,
            2,
            "quoted",
            (-4, 5),
            &[Some("178000"), None, Some("26500")],
            c,
        )?;
        Ok(())
    }
}

pub fn load(cx: &Cx) -> Rpc {
    if documents(cx)? > 0 {
        return Ok(json!({ "added": false }));
    }
    let mut l = Load {
        cx,
        ships: vec![],
        places: vec![],
        suppliers: vec![],
    };
    l.things()?;
    l.finished()?;
    l.late()?;
    l.partly()?;
    l.comparison()?;
    let urgent = json!({ "class": "equipment", "urgency": "high", "needed": l.day(6) });
    l.request(
        1,
        "title_waiting",
        -1,
        &[("hook", 13), ("light", 2)],
        true,
        urgent,
    )?;
    db::put_setting(
        cx.c,
        LAST_MOVE,
        &json!(cx.count("SELECT coalesce(max(id), 0) FROM moves", [])?),
    )?;
    Ok(json!({ "added": true }))
}

// ---------- taking away ----------

/// Takes away the made-up cases with all that was made from them. A ship, part or supplier that is in somebody's own documents by now
/// stays and becomes their own.
pub fn clear(cx: &Cx) -> Rpc {
    let n = documents(cx)?;
    let cases = "(SELECT id FROM cases WHERE sample = 1)";
    let orders = format!("(SELECT id FROM orders WHERE case_id IN {cases})");
    let gone = format!("p.sample = 1 AND NOT {PART_KEPT}");
    // What such an order brought for a part that stays goes out again, as far as it is still there.
    let sql = format!(
        "SELECT m.part_id, m.ship_id, sum(m.delta) AS n, max(s.qty) AS now FROM moves m JOIN parts p ON p.id = m.part_id
        JOIN stock s ON s.part_id = m.part_id AND s.ship_id = m.ship_id WHERE m.order_id IN {orders} AND NOT ({gone})
        GROUP BY m.part_id, m.ship_id HAVING sum(m.delta) > 0"
    );
    for m in cx.rows(&sql, [])? {
        let delta = -m.n("n").min(m.n("now"));
        if delta < 0 {
            let (part, ship) = (m.n("part_id"), m.n("ship_id"));
            move_by(
                cx,
                &Move {
                    part,
                    ship,
                    delta,
                    kind: "unreceive",
                    date: &cx.day,
                    used_for: "",
                    reason: "",
                    order: None,
                    delivery_line: None,
                },
            )?;
        }
    }
    cx.run(
        &format!(
            "UPDATE moves SET order_id = NULL, delivery_line_id = NULL WHERE order_id IN {orders}"
        ),
        [],
    )?;
    let files = format!(
        "(owner = 'request' AND owner_id IN (SELECT id FROM requests WHERE case_id IN {cases})
            OR owner = 'quote_request' AND owner_id IN (SELECT id FROM quote_requests WHERE case_id IN {cases})
            OR owner = 'asked' AND owner_id IN (SELECT a.id FROM asked a JOIN quote_requests q ON q.id = a.quote_request_id WHERE q.case_id IN {cases})
            OR owner = 'order' AND owner_id IN {orders} OR owner = 'delivery' AND owner_id IN (SELECT id FROM deliveries WHERE order_id IN {orders})
            OR owner = 'part' AND owner_id IN (SELECT p.id FROM parts p WHERE {gone}))"
    );
    let paths = cx.rows(&format!("SELECT path FROM files WHERE {files}"), [])?;
    cx.run(&format!("DELETE FROM files WHERE {files}"), [])?;
    cx.run(&format!("DELETE FROM parts AS p WHERE {gone}"), [])?;
    cx.run(
        &format!("DELETE FROM deliveries WHERE order_id IN {orders}"),
        [],
    )?;
    for table in ["orders", "quote_requests", "requests"] {
        cx.run(&format!("DELETE FROM {table} WHERE case_id IN {cases}"), [])?;
    }
    cx.run("DELETE FROM cases WHERE sample = 1", [])?;
    cx.run(
        "DELETE FROM suppliers WHERE sample = 1 AND id NOT IN (SELECT supplier_id FROM asked)
            AND id NOT IN (SELECT supplier_id FROM orders WHERE supplier_id IS NOT NULL)",
        [],
    )?;
    cx.run("DELETE FROM ships WHERE sample = 1 AND id NOT IN (SELECT ship_id FROM cases) AND id NOT IN (SELECT ship_id FROM moves)", [])?;
    for table in ["ships", "suppliers", "parts"] {
        cx.run(
            &format!("UPDATE {table} SET sample = 0 WHERE sample = 1"),
            [],
        )?;
    }
    for p in paths {
        let _ = std::fs::remove_file(cx.env.data.join(p.s("path")));
    }
    Ok(json!({ "n": n }))
}
