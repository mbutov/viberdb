//! Writes a small made-up Viber profile for the pictures of the web interface in the README and on the site
//! (spec 022 FR-031): a family group with a reply, reactions, a link, a call and a photo, a few other chats,
//! avatars, in the tables of Viber 29.x (the schema of tests/support/history.rs; the database is not
//! encrypted). Every name, phone and text is invented, the pictures of `examples/demo/` are drawn for it.
//!
//! `cargo run --example demo-screenshot -- DIR [en|ru]` writes the profile `DIR`; with `later` as the third
//! argument, the same profile some time after: Anna has a new avatar and one message is deleted in Viber, so
//! a backup copy made before and after shows both. `examples/screenshots.mjs` makes the pictures.
#![allow(
    clippy::unwrap_used,
    clippy::print_stderr,
    clippy::exit,
    reason = "a tool for the pictures of the documentation, not the program"
)]

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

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
    (10, 4, 1651, 1, ["Don't tell Grandma, it's a surprise!", "Бабушке не говорите, это сюрприз!"], ""),
    (10, 3, 1660, 1, ["Charcoal bought, chairs are in the garage.", "Уголь купил, стулья в гараже."], ""),
    (10, 2, 1668, 1, ["Dad says the forecast is sunny.", "Папа говорит, обещают солнце."], ""),
    (10, 1, 1675, 1, ["See you all on Sunday!", "До воскресенья!"], ""),
    (40, 8, 1700, 1, ["I'll be a little late on the 10th.", "10-го немного опоздаю."], ""),
    (20, 4, 1702, 1, ["Bought the cake, a chocolate one.", "Купила торт, шоколадный."], ""),
    (
        10,
        4,
        1704,
        2,
        ["Bought the cake!", "Торт куплен!"],
        r#"{"fileInfo": {"FileName": "cake.jpg", "FileSize": 25615}}"#,
    ),
];

/// The message deleted in Viber `later` (its place, 1-based).
const DELETED: i64 = 18;

/// A picture of `examples/demo/`: its name and its bytes.
macro_rules! picture {
    ($name:literal) => {
        ($name, include_bytes!(concat!("demo/", $name, ".jpg")).as_slice())
    };
}

/// The avatars of the people (the others have none) and of the groups, by id.
const AVATARS: [(i64, (&str, &[u8])); 7] = [
    (1, picture!("me")),
    (2, picture!("mom")),
    (3, picture!("dad")),
    (4, picture!("anna-before")),
    (5, picture!("alex")),
    (6, picture!("grandma")),
    (7, picture!("kate")),
];
const ICONS: [(i64, (&str, &[u8])); 2] = [(10, picture!("family")), (40, picture!("books"))];
/// The avatar of Anna `later`.
const ANNA: (&str, &[u8]) = picture!("anna");
const CAKE: (&str, &[u8]) = picture!("cake");

/// The reactions: the place of the message (1-based), who, the kind.
const REACTIONS: [(i64, i64, &str); 5] = [(15, 2, "1"), (15, 4, "1"), (17, 2, "6"), (21, 3, "1"), (24, 2, "1")];

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// The people and the chats with their members, in language `lang` (the place in the pairs of names).
fn people_and_chats(s: &mut String, lang: usize) {
    for (id, names, number) in PEOPLE {
        let _ = writeln!(
            s,
            "insert into Contact(ContactID, Name, ClientName, Number, MID) values ({id}, {}, '', '{number}', 'mid-{id}');",
            quote(names[lang])
        );
    }
    for (id, names, group, members) in CHATS {
        let flags = if group { 4 } else { 0 };
        let _ =
            writeln!(s, "insert into ChatInfo(ChatID, Name, Flags) values ({id}, {}, {flags});", quote(names[lang]));
        for m in std::iter::once(&1).chain(members) {
            let _ = writeln!(s, "insert into ChatRelation values ({id}, {m});");
        }
    }
    for (table, key, column, pictures) in
        [("Contact", "ContactID", "DownloadID", &AVATARS[..]), ("ChatInfo", "ChatID", "IconID", &ICONS[..])]
    {
        for (id, (name, _)) in pictures {
            let _ = writeln!(s, "update {table} set {column} = '{name}' where {key} = {id};");
        }
    }
}

/// The time of `minute` after the start, epoch ms: a recent week of the release the pictures were made for.
fn ms(minute: i64) -> i64 {
    let start = chrono::NaiveDate::from_ymd_opt(2026, 12, 21).unwrap().and_hms_opt(9, 0, 0).unwrap().and_utc();
    start.timestamp_millis() + minute * 60_000
}

fn messages(s: &mut String, lang: usize) {
    for (i, (chat, who, minute, code, body, info)) in MESSAGES.iter().enumerate() {
        let id = i64::try_from(i).unwrap() + 1;
        // the text a reply quotes
        let info = info.replace(MESSAGES[11].4[0], MESSAGES[11].4[lang]);
        let _ = writeln!(
            s,
            "insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body, Info,
                                PayloadPath, ThumbnailPath, MessageFlag, Duration)
             values ({id}, {}, {}, {chat}, {who}, {}, {code}, {}, {}, '{}', '', 0, {});",
            ms(*minute),
            i64::from(*who == 1),
            1000 + id,
            quote(body[lang]),
            if info.is_empty() { "null".to_string() } else { quote(&info) },
            if *code == 2 { "/elsewhere/cake.jpg" } else { "" },
            if *code == 80 { 205 } else { 0 }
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
}

/// The SQL of the whole database.
fn database(lang: usize, later: bool) -> String {
    let mut s = history::sql(history::Schema::S83);
    s.push_str(
        "delete from Contact; delete from ChatInfo; delete from ChatRelation; delete from Events;
         delete from Reactions; alter table Events add column Duration INTEGER DEFAULT 0;
         alter table Contact add column DownloadID TEXT; alter table Contact add column DateOfBirth TEXT;
         alter table ChatInfo add column IconID TEXT;\n",
    );
    people_and_chats(&mut s, lang);
    s.push_str("update Contact set DateOfBirth = '1994-05-17' where ContactID = 4;\n");
    messages(&mut s, lang);
    if later {
        let _ = writeln!(s, "update Contact set DownloadID = '{}' where ContactID = 4;", ANNA.0);
        let _ = writeln!(s, "delete from Events where EventID = {DELETED};");
    }
    s
}

/// Writes `sql` into a new database at `path`.
fn write_db(path: &Path, sql: &str) {
    let _ = fs::remove_file(path);
    rusqlite::Connection::open(path).unwrap().execute_batch(sql).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(dir) = args.first().map(Path::new) else {
        eprintln!("usage: cargo run --example demo-screenshot -- DIR [en|ru] [later]");
        std::process::exit(1);
    };
    let lang = usize::from(args.get(1).is_some_and(|l| l == "ru"));
    let later = args.get(2).is_some_and(|l| l == "later");
    let phone = history::OWNER.trim_start_matches('+');
    let account = dir.join(phone);
    for d in [account.join("Avatars"), account.join("Icons"), dir.join("ViberDownloads")] {
        fs::create_dir_all(d).unwrap();
    }
    write_db(
        &dir.join("config.db"),
        &format!(
            "create table Accounts(ID TEXT, NickName TEXT, TimeStamp INT, IsDefault INT);
             insert into Accounts values ('{phone}', 'Me', 1700000000, 1);"
        ),
    );
    write_db(&account.join("viber.db"), &database(lang, later));
    for (name, bytes) in AVATARS.iter().map(|a| a.1).chain([ANNA]) {
        fs::write(account.join("Avatars").join(name), bytes).unwrap();
    }
    for (_, (name, bytes)) in ICONS {
        fs::write(account.join("Icons").join(format!("{name}.jpg")), bytes).unwrap();
    }
    fs::write(dir.join("ViberDownloads").join(format!("{}.jpg", CAKE.0)), CAKE.1).unwrap();
}
