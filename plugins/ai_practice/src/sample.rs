//! Made-up records to look around with. Each record is marked, so that clearing them leaves what the person did.
use crate::app::Cx;
use crate::calc;
use crate::catalog;
use crate::db::{all, count as number, one};
use crate::learn::set_unit;
use crate::rpc::{Out, Rpc};
use crate::{ai, made, practice, task, test};
use serde_json::{Value, json};

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

struct Sample<'a> {
    x: &'a Cx<'a>,
}

/// How many records are made up.
pub fn count(x: &Cx) -> Out<i64> {
    let mut n = 0;
    for table in ["enrolled", "subs", "tests", "sessions", "made"] {
        n += number(x.c, &format!("SELECT count(*) FROM {table} WHERE sample = 1"), [])?;
    }
    Ok(n)
}

pub fn load(x: &Cx, _: &Value) -> Rpc {
    if count(x)? > 0 {
        return Ok(json!({ "added": false }));
    }
    let s = Sample { x };
    if s.enroll("c02", 6 * DAY, "test")? {
        s.finished()?;
    }
    if s.enroll("c05", 3 * DAY, "steps")? {
        s.units("c05")?;
    }
    if s.enroll("c07", 5 * DAY, "test")? {
        s.not_passed()?;
    }
    s.role()?;
    s.story()?;
    s.drill()?;
    s.made()?;
    Ok(json!({ "added": true }))
}

struct Talk<'a> {
    kind: &'a str,
    state: &'a str,
    topic: String,
    title: String,
    intro: String,
    task: catalog::Task,
    course: Option<&'a str>,
    secs: i64,
    score: Option<i64>,
    result: Value,
    at: i64,
}

impl Sample<'_> {
    fn t(&self, key: &str) -> String {
        self.x.t(&format!("sample_data.{key}"))
    }

    /// Sentences kept one by one, so that a quotation is always found in them.
    fn join(&self, keys: &[&str]) -> String {
        let space = if matches!(self.x.env.lang.as_str(), "ja" | "zh-Hans") { "" } else { " " };
        keys.iter().map(|k| self.t(k)).collect::<Vec<_>>().join(space)
    }

    /// Puts a course among the person's own, unless they did something in it already.
    fn enroll(&self, course: &str, ago: i64, last: &str) -> Out<bool> {
        for table in ["enrolled", "units", "subs", "tests", "sessions"] {
            if number(self.x.c, &format!("SELECT count(*) FROM {table} WHERE course = ?1"), [course])? > 0 {
                return Ok(false);
            }
        }
        self.x.c.execute("INSERT INTO enrolled (course, at, fav, last_unit, sample) VALUES (?1, ?2, ?3, ?4, 1)", (course, self.x.now - ago, course == "c05", last))?;
        Ok(true)
    }

    fn units(&self, course: &str) -> Out<()> {
        ["read", "steps"].iter().try_for_each(|u| set_unit(self.x, course, u, "done", None, true))
    }

    fn talk(&self, t: Talk) -> Out<i64> {
        self.x.c.execute(
            "INSERT INTO sessions (kind, state, topic, title, intro, scene, goals, me, ai, prompt, opening, first, course, unit, secs, score, result, by_who, at, done_at, sample)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'ai', ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, 1)",
            rusqlite::params![
                t.kind, t.state, t.topic, t.title, t.intro, t.task.scene, json!(t.task.goals).to_string(), t.task.me, t.task.ai, t.task.prompt.join("\n\n"), t.task.opening,
                t.course, t.course.map(|_| "task"), t.secs, t.score, t.result.to_string(), t.score.map(|_| "ai"), t.at, t.score.map(|_| t.at + t.secs * 1000)
            ],
        )?;
        Ok(self.x.c.last_insert_rowid())
    }

    /// `[{goal, v, quote}]`; a mark and the key of the sentence that shows it.
    fn goals(&self, goals: &[String], marks: &[(&str, &str)]) -> Value {
        goals.iter().zip(marks).map(|(goal, (v, quote))| json!({ "goal": goal, "v": v, "quote": if quote.is_empty() { String::new() } else { self.t(quote) } })).collect()
    }

    fn notes(&self, at: &str, better: usize) -> Value {
        let better: Vec<Value> = (1..=better).map(|n| json!({ "do": self.t(&format!("{at}.better{n}_do")), "say": self.t(&format!("{at}.better{n}_say")) })).collect();
        json!({ "analysis": self.t(&format!("{at}.analysis")), "good": [self.t(&format!("{at}.good1")), self.t(&format!("{at}.good2"))], "better": better })
    }

    fn sub(&self, course: &str, text: &str, session: Option<i64>, goals: &Value, comment: &str, at: i64) -> Out<()> {
        let marks: Vec<String> = goals.as_array().into_iter().flatten().map(|g| crate::rpc::s(g, "v")).collect();
        let score = calc::goal_score(&marks);
        self.x.c.execute(
            "INSERT INTO subs (course, unit, kind, text, session, at, state, goals, score, comment, pass, by_who, sample) VALUES (?1, 'task', ?2, ?3, ?4, ?5, 'done', ?6, ?7, ?8, ?9, 'ai', 1)",
            (course, if session.is_some() { "chat" } else { "text" }, text, session, at, goals.to_string(), score, comment, score as f64 >= calc::PASS),
        )?;
        task::settle(self.x, course, "task")
    }

    /// A test with every answer right but those to `wrong`, which have to be of a kind with places to choose.
    fn test(&self, course: &str, wrong: &[usize], at: i64) -> Out<()> {
        let questions = test::questions(self.x, course, "test");
        let answer = |(n, q): (usize, &Value)| {
            if !wrong.contains(&n) {
                return q["answer"].clone();
            }
            match q["type"].as_str().unwrap_or_default() {
                "one" => json!(if q["answer"] == "1" { "2" } else { "1" }),
                "match" => json!({ "1": q["answer"]["2"], "2": q["answer"]["1"], "3": q["answer"]["3"] }),
                _ => json!(["1", "2", "3", "4"]),
            }
        };
        let answers: Vec<Value> = questions.iter().enumerate().map(answer).collect();
        let kept = (course, json!(questions).to_string(), json!(answers).to_string(), at);
        self.x.c.execute("INSERT INTO tests (course, unit, questions, answers, at, sample) VALUES (?1, 'test', ?2, ?3, ?4, 1)", kept)?;
        test::close(self.x, self.x.c.last_insert_rowid(), &questions, &answers, at + 6 * 60_000)?;
        test::settle(self.x, course, "test")
    }

    fn task_of(&self, course: &str) -> Out<catalog::Task> {
        Ok(task::of(self.x, course, "task")?.unwrap_or_default())
    }

    /// The angry customer: a first answer that was not enough, then a talk that was.
    fn finished(&self) -> Out<()> {
        let at = self.x.now - 5 * DAY;
        self.units("c02")?;
        let t = self.task_of("c02")?;
        let before = self.goals(&t.goals, &[("yes", "before.a"), ("yes", "before.b"), ("some", "before.c"), ("some", "before.d"), ("no", "")]);
        self.sub("c02", &self.join(&["before.a", "before.b", "before.c", "before.d"]), None, &before, &self.t("before.comment"), at)?;
        let mut result = self.notes("chat", 2);
        result["goals"] = self.goals(&t.goals, &[("yes", "chat.me1a"), ("yes", "chat.me1c"), ("some", "chat.me2b"), ("yes", "chat.me2a"), ("no", "")]);
        let (goals, comment) = (result["goals"].clone(), self.t("chat.analysis"));
        let lines = [("ai", self.t("chat.ai1")), ("me", self.join(&["chat.me1a", "chat.me1b", "chat.me1c"])), ("ai", self.t("chat.ai2")), ("me", self.join(&["chat.me2a", "chat.me2b"])), ("ai", self.t("chat.ai3"))];
        let id = self.talk(Talk { kind: "try", state: "done", topic: t.title.clone(), title: t.title.clone(), intro: String::new(), task: t, course: Some("c02"), secs: 161, score: Some(70), result, at: at + HOUR })?;
        self.say(id, at + HOUR, &lines)?;
        let text = practice::to_hand_in(self.x, id, "c02", "task")?;
        self.sub("c02", &text, Some(id), &goals, &comment, at + HOUR + 5 * 60_000)?;
        self.test("c02", &[3], at + 2 * HOUR)
    }

    /// The table of sales: the task is done, the test is not passed yet.
    fn not_passed(&self) -> Out<()> {
        let at = self.x.now - 4 * DAY;
        self.units("c07")?;
        let goals = self.goals(&self.task_of("c07")?.goals, &[("yes", "sheet.a"), ("yes", "sheet.b"), ("yes", "sheet.c"), ("yes", "sheet.d"), ("no", "")]);
        self.sub("c07", &self.join(&["sheet.a", "sheet.b", "sheet.c", "sheet.d"]), None, &goals, &self.t("sheet.comment"), at)?;
        self.test("c07", &[2, 3, 4], at + HOUR)
    }

    fn say(&self, id: i64, at: i64, lines: &[(&str, String)]) -> Out<()> {
        lines.iter().enumerate().try_for_each(|(i, (who, text))| practice::speak(self.x, id, who, text, false, at + i as i64 * 35_000))
    }

    fn role(&self) -> Out<()> {
        let at = self.x.now - 2 * DAY;
        let t = |k: &str| self.t(&format!("role.{k}"));
        let goals: Vec<String> = (1..=5).map(|n| t(&format!("g{n}"))).collect();
        let mut result = self.notes("role", 2);
        result["goals"] = self.goals(&goals, &[("yes", "role.me1a"), ("yes", "role.me1b"), ("yes", "role.me2a"), ("some", "role.me3a"), ("no", "")]);
        let task = catalog::Task { scene: t("scene"), goals, me: t("me"), ai: t("ai"), prompt: vec![t("prompt")], opening: t("ai1"), ..Default::default() };
        let id = self.talk(Talk { kind: "role", state: "done", topic: t("topic"), title: t("title"), intro: String::new(), task, course: None, secs: 214, score: Some(70), result, at })?;
        let lines = [("ai", t("ai1")), ("me", self.join(&["role.me1a", "role.me1b"])), ("ai", t("ai2")), ("me", self.join(&["role.me2a", "role.me2b"])), ("ai", t("ai3")), ("me", t("me3a")), ("ai", t("ai4"))];
        self.say(id, at, &lines)
    }

    fn story(&self) -> Out<()> {
        let at = self.x.now - 3 * DAY;
        let t = |k: &str| self.t(&format!("story.{k}"));
        let mut result = self.notes("story", 1);
        result["goals"] = json!([]);
        let scenes = [("phone", [45, 90, 30], 0), ("two", [80, 25, 50], 0), ("desk", [50, 20, 90], 2)];
        let score = calc::story_score(&scenes.map(|(_, scores, picked)| scores[picked]));
        let id = self.talk(Talk { kind: "story", state: "done", topic: t("topic"), title: t("title"), intro: t("intro"), task: catalog::Task::default(), course: None, secs: 143, score, result, at })?;
        for (i, (art, scores, picked)) in scenes.iter().enumerate() {
            let s = i + 1;
            let option = |o: usize| json!({ "title": t(&format!("s{s}o{o}_title")), "line": t(&format!("s{s}o{o}_line")), "remark": t(&format!("s{s}o{o}_remark")), "score": scores[o - 1] });
            practice::add_scene(self.x, id, &t(&format!("s{s}")), art, &(1..=3).map(option).collect(), Some(*picked))?;
        }
        Ok(())
    }

    /// Four questions answered, one of them right, and a fifth on the screen.
    fn drill(&self) -> Out<()> {
        let t = |k: &str| self.t(&format!("drill.{k}"));
        let id = self.talk(Talk { kind: "drill", state: "live", topic: t("topic"), title: t("topic"), intro: t("intro"), task: catalog::Task::default(), course: None, secs: 0, score: None, result: Value::Null, at: self.x.now - DAY })?;
        let mut mastery = calc::MASTERY;
        for n in 1..=5 {
            let options = ["a", "b", "c", "d"].map(|o| (t(&format!("q{n}.{o}")), t(&format!("q{n}.{o}_why"))));
            let q = ai::mix(t(&format!("q{n}.ask")), options.to_vec());
            let question = practice::add_question(self.x, id, &q, "easy", None, true)?;
            if n < 5 {
                let right = n == 4;
                mastery = calc::mastery(mastery, right);
                let picked = if right { q.answer } else { (q.answer + 1) % 4 };
                self.x.c.execute("UPDATE questions SET picked = ?2, mastery = ?3 WHERE id = ?1", (question, picked as i64, mastery))?;
            }
        }
        self.x.c.execute("UPDATE sessions SET mastery = ?2, hits = 1, total = 4, streak = 1 WHERE id = ?1", (id, mastery))?;
        Ok(())
    }

    fn made(&self) -> Out<()> {
        let at = self.x.now - 2 * DAY - HOUR;
        let t = |k: &str| self.t(&format!("made.{k}"));
        let quiz: Value = (1..=calc::QUIZ)
            .map(|n| {
                let options = ["a", "b", "c", "d"].map(|o| (t(&format!("q{n}.{o}")), String::new()));
                let q = ai::mix(t(&format!("q{n}.ask")), options.to_vec());
                json!({ "ask": q.ask, "options": q.options.iter().map(|o| &o.0).collect::<Vec<_>>(), "answer": q.answer, "why": t(&format!("q{n}.why")) })
            })
            .collect();
        let task = |k: &str| t(&format!("task.{k}"));
        let list = |k: &str, n: usize| (1..=n).map(|i| task(&format!("{k}{i}"))).collect::<Vec<_>>();
        let task = json!({ "title": task("title"), "scene": task("scene"), "todo": task("todo"), "prompt": list("prompt", 3), "goals": list("g", 5), "how": task("how"), "first": "me", "me": task("me"), "ai": task("ai"), "opening": "" });
        self.x.c.execute(
            "INSERT INTO made (topic, title, about, way, lang, at, quiz, task, told, sample) VALUES (?1, ?2, ?3, 'brief', ?4, ?5, ?6, ?7, 1, 1)",
            (t("topic"), t("title"), t("about"), &self.x.env.lang, at, quiz.to_string(), task.to_string()),
        )?;
        let id = self.x.c.last_insert_rowid();
        let course = format!("m{id}");
        for (i, art) in ["two", "mail", "desk", "phone"].iter().enumerate() {
            let c = |k: &str| t(&format!("ch{}.{k}", i + 1));
            let mut text = format!("{}\n\n## {}\n- {}\n- {}\n- {}\n\n{}\n\n", c("p1"), c("h1"), c("l1"), c("l2"), c("l3"), c("p2"));
            text += &if i == 0 {
                format!("## {}\n| {} | {} |\n| {} | {} |\n| {} | {} |\n", c("h2"), c("t1a"), c("t1b"), c("t2a"), c("t2b"), c("t3a"), c("t3b"))
            } else {
                format!("```\n{}\n```\n", c("x1"))
            };
            text += &format!("\n{}", c("p3"));
            let read = (i < 2).then_some(at + HOUR);
            self.x.c.execute("INSERT INTO chapters (made, n, title, covers, text, art, read_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", (id, i as i64 + 1, c("title"), c("covers"), text, art, read))?;
            if read.is_some() {
                set_unit(self.x, &course, &format!("ch{}", i + 1), "done", None, true)?;
            }
        }
        self.x.c.execute("INSERT INTO enrolled (course, at, last_unit, sample) VALUES (?1, ?2, 'ch2', 1)", (&course, at))?;
        Ok(())
    }
}

/// Takes the made-up records away. What the person did in a course of the sample stays, and the course with it.
pub fn clear(x: &Cx, _: &Value) -> Rpc {
    let n = count(x)?;
    for id in all(x.c, "SELECT id FROM sessions WHERE sample = 1", [], |r| r.get::<_, i64>(0))? {
        practice::remove(x, id)?;
    }
    for table in ["subs", "tests", "units"] {
        x.c.execute(&format!("DELETE FROM {table} WHERE sample = 1"), [])?;
    }
    for (course, unit) in task::units_with_subs(x)? {
        task::settle(x, &course, &unit)?;
    }
    for (course, unit) in test::units_with_tests(x)? {
        test::settle(x, &course, &unit)?;
    }
    for course in all(x.c, "SELECT course FROM enrolled WHERE sample = 1", [], |r| r.get::<_, String>(0))? {
        let own = "SELECT 1 FROM units WHERE course = ?1 UNION ALL SELECT 1 FROM subs WHERE course = ?1 UNION ALL SELECT 1 FROM tests WHERE course = ?1 UNION ALL SELECT 1 FROM sessions WHERE course = ?1 UNION ALL SELECT 1 FROM drafts WHERE course = ?1 AND text <> ''";
        let own = one(x.c, own, [&course], |_| Ok(()))?.is_some();
        let made = course.strip_prefix('m').and_then(|id| id.parse::<i64>().ok());
        match made {
            Some(id) if !own => made::remove(x, id)?,
            Some(id) => {
                x.c.execute("UPDATE made SET sample = 0 WHERE id = ?1", [id])?;
            }
            None => {}
        }
        let sql = if own { "UPDATE enrolled SET sample = 0 WHERE course = ?1" } else { "DELETE FROM enrolled WHERE course = ?1" };
        x.c.execute(sql, [&course])?;
    }
    for id in all(x.c, "SELECT id FROM made WHERE sample = 1", [], |r| r.get::<_, i64>(0))? {
        made::remove(x, id)?;
    }
    Ok(json!({ "n": n }))
}
