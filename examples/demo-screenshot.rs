//! Writes a small made-up history for the pictures of the web interface in the README and on the site (spec
//! 022 FR-031): a family group with a reply, reactions, a link, a call, and a few other chats, in the
//! tables of Viber 29.x (the schema of tests/support/history.rs). Every name, phone and text is invented.
//!
//! `cargo run --example demo-screenshot -- FILE [en|ru]`, then `viberdb --plain FILE web`.
#![allow(
    clippy::unwrap_used,
    clippy::print_stderr,
    clippy::exit,
    reason = "a tool for the pictures of the documentation, not the program"
)]

use std::fmt::Write as _;

#[path = "../tests/support/history.rs"]
mod history;

/// The people: id, name in the address book, number (invented, of the shape Viber keeps).
const PEOPLE: [(i64, [&str; 2], &str); 9] = [
    (1, ["Me", "Я"], history::OWNER),
    (2, ["Mom", "Мама"], "+375000000102"),
    (3, ["Dad", "Папа"], "+375000000103"),
    (4, ["Anna", "Аня"], "+375000000104"),
    (5, ["Alex Morgan", "Алексей Морозов"], "+375000000105"),
    (6, ["Grandma", "Бабушка"], "+375000000106"),
    (7, ["Kate", "Катя"], "+375000000107"),
    (8, ["Oleg", "Олег"], "+375000000108"),
    (9, ["Mr. Brown, 3rd floor", "Сосед с 3-го этажа"], "+375000000109"),
];

/// The chats: id, name (a group) or "" (a direct chat), group, members besides the owner.
const CHATS: [(i64, [&str; 2], bool, &[i64]); 6] = [
    (10, ["Family", "Семья"], true, &[2, 3, 4]),
    (20, ["", ""], false, &[4]),
    (30, ["", ""], false, &[5]),
    (40, ["Book club", "Книжный клуб"], true, &[4, 7, 8]),
    (50, ["", ""], false, &[6]),
    (60, ["Neighbours", "Соседи"], true, &[8, 9]),
];

/// A message: chat, author, minutes after the start, type code, body, info.
type Msg = (i64, i64, i64, i64, [&'static str; 2], &'static str);

/// The messages, oldest first; the reply quotes the message of its token (1000 + its place in this list + 1).
const MESSAGES: [Msg; 24] = [
    (60, 9, 0, 1, ["The water will be off on Thursday from 10 to 14.", "В четверг с 10 до 14 не будет воды."], ""),
    (60, 8, 12, 1, ["Thanks for the warning!", "Спасибо, что предупредили!"], ""),
    (50, 6, 300, 1, ["Did you get home all right?", "Как доехали?"], ""),
    (50, 1, 320, 1, ["Yes, all fine. Thank you for the pies!", "Хорошо, спасибо за пироги!"], ""),
    (
        40,
        7,
        900,
        1,
        [
            "Next book: \"The Name of the Rose\". Meeting on the 10th.",
            "Следующая книга - \"Имя розы\". Встречаемся 10-го.",
        ],
        "",
    ),
    (40, 4, 910, 1, ["Great choice, I have it.", "Отличный выбор, у меня есть."], ""),
    (30, 5, 1500, 1, ["Can you send the report by Friday?", "Пришлёшь отчёт к пятнице?"], ""),
    (30, 1, 1530, 1, ["Sure, it will be ready on Thursday.", "Да, будет готов в четверг."], ""),
    (20, 4, 1600, 80, ["", ""], r#"{"desktop_info": {"call_type": 0, "call_status": 4}}"#),
    (
        20,
        4,
        1610,
        1,
        ["Mom asks about Sunday, did she write to you?", "Мама спрашивает про воскресенье, она тебе писала?"],
        "",
    ),
    (20, 1, 1612, 1, ["Not yet, I'll look.", "Ещё нет, посмотрю."], ""),
    (10, 2, 1620, 1, ["Good morning! Who is coming on Sunday?", "Доброе утро! Кто приедет в воскресенье?"], ""),
    (10, 4, 1624, 1, ["Me! I'll bring the cake.", "Я! Привезу торт."], ""),
    (10, 3, 1631, 1, ["I'll light the grill if the weather holds.", "Разожгу мангал, если погода не подведёт."], ""),
    (
        10,
        1,
        1640,
        1,
        ["We'll be there at two.", "Будем к двум."],
        r#"{"quote": {"token": 1012, "text": "Good morning! Who is coming on Sunday?"}}"#,
    ),
    (10, 2, 1642, 1, ["Wonderful, I'll make the soup you like.", "Чудесно, сварю твой любимый суп."], ""),
    (
        10,
        4,
        1650,
        1,
        [
            "The recipe of the apple pie: https://example.org/apple-pie",
            "Рецепт шарлотки: https://example.org/apple-pie",
        ],
        "",
    ),
    (10, 4, 1651, 1, ["This one, for Grandma.", "Вот этот, для бабушки."], ""),
    (10, 3, 1660, 1, ["Charcoal bought, chairs are in the garage.", "Уголь купил, стулья в гараже."], ""),
    (10, 2, 1668, 1, ["Dad says the forecast is sunny.", "Папа говорит, обещают солнце."], ""),
    (10, 1, 1675, 1, ["See you all on Sunday!", "До воскресенья!"], ""),
    (40, 8, 1700, 1, ["I'll be a little late on the 10th.", "10-го немного опоздаю."], ""),
    (20, 4, 1702, 1, ["Bought the cake, a chocolate one.", "Купила торт, шоколадный."], ""),
    (10, 4, 1704, 1, ["Bought the cake!", "Торт куплен!"], ""),
];

/// The reactions: the place of the message (1-based), who, the kind.
const REACTIONS: [(i64, i64, &str); 5] = [(15, 2, "1"), (15, 4, "1"), (17, 2, "6"), (21, 3, "1"), (24, 2, "1")];

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: cargo run --example demo-screenshot -- FILE [en|ru]");
        std::process::exit(1);
    };
    let ru = usize::from(args.next().as_deref() == Some("ru"));
    // the start: 9:00 UTC five days before the last message, so the pictures show a recent week
    let start = chrono::NaiveDate::from_ymd_opt(2026, 12, 21).unwrap().and_hms_opt(9, 0, 0).unwrap().and_utc();
    let ms = |minute: i64| start.timestamp_millis() + minute * 60_000;
    let mut s = history::sql(history::Schema::S83);
    s.push_str(
        "delete from Contact; delete from ChatInfo; delete from ChatRelation; delete from Events;
         delete from Reactions; alter table Events add column Duration INTEGER DEFAULT 0;\n",
    );
    for (id, names, number) in PEOPLE {
        let _ = writeln!(
            s,
            "insert into Contact(ContactID, Name, ClientName, Number, MID) values ({id}, {}, '', '{number}', 'mid-{id}');",
            quote(names[ru])
        );
    }
    for (id, names, group, members) in CHATS {
        let _ = writeln!(s, "insert into ChatInfo values ({id}, {}, {});", quote(names[ru]), if group { 4 } else { 0 });
        for m in std::iter::once(&1).chain(members) {
            let _ = writeln!(s, "insert into ChatRelation values ({id}, {m});");
        }
    }
    for (i, (chat, who, minute, code, body, info)) in MESSAGES.iter().enumerate() {
        let id = i64::try_from(i).unwrap() + 1;
        let info = if ru == 1 {
            info.replace("Good morning! Who is coming on Sunday?", MESSAGES[11].4[1])
        } else {
            info.to_string()
        };
        let duration = if *code == 80 { 205 } else { 0 };
        let _ = writeln!(
            s,
            "insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body, Info,
                                PayloadPath, ThumbnailPath, MessageFlag, Duration)
             values ({id}, {}, {}, {chat}, {who}, {}, {code}, {}, {}, '', '', 0, {duration});",
            ms(*minute),
            i64::from(*who == 1),
            1000 + id,
            quote(body[ru]),
            if info.is_empty() { "null".to_string() } else { quote(&info) }
        );
    }
    for (n, (place, who, kind)) in REACTIONS.iter().enumerate() {
        let (chat, _, minute, ..) = MESSAGES[usize::try_from(*place).unwrap() - 1];
        let id = 100 + i64::try_from(n).unwrap();
        let _ = writeln!(
            s,
            "insert into Reactions values ({id}, {chat}, {}, {who}, '{kind}', {}, {});",
            1000 + place,
            ms(minute + 1),
            2000 + id
        );
    }
    rusqlite::Connection::open(&path).unwrap().execute_batch(&s).unwrap();
}
