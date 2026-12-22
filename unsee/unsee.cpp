// viberdb-unsee - opens a Viber Desktop database encrypted with SQLite SEE through the SQLite
// driver shipped with Viber (<viber>/plugins/sqldrivers/libqsqlite.so) and checks a key, removes
// the encryption of the file in place (decrypt: SEE rewrites every page, the result is the same
// database page by page), or exports the whole database (tables with their definitions, data, indexes,
// views, triggers) into a plain SQLite file (export: for a driver that cannot decrypt in place).
//
//   VIBER_HEXKEY=<hex> viberdb-unsee check   <encrypted.db>
//   VIBER_HEXKEY=<hex> viberdb-unsee decrypt <encrypted.db>
//   VIBER_HEXKEY=<hex> viberdb-unsee export  <encrypted.db> <plain.db>
//
// The key is taken from the environment so that it does not show up in the process list.
// The encrypted file is opened as given: callers pass a snapshot copy, never the live
// database of a running Viber (decrypt changes the file it gets).
// Exit codes: 0 ok, 2 usage, 3 wrong key or unreadable database, 4 decrypt or export failed.

#include <QCoreApplication>
#include <QSqlDatabase>
#include <QSqlError>
#include <QList>
#include <QRegularExpression>
#include <QSqlQuery>
#include <QStringList>

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>

static int fail(const char* what, const QString& detail, int code) {
    std::fprintf(stderr, "viberdb-unsee: %s: %s\n", what, detail.toUtf8().constData());
    return code;
}

struct Object {
    QString type, name, sql;
};

static QString quoted(QString name) {
    name.replace(QLatin1Char('"'), QStringLiteral("\"\""));
    return QLatin1Char('"') + name + QLatin1Char('"');
}

// "CREATE [UNIQUE|VIRTUAL] TABLE|INDEX|VIEW|TRIGGER [IF NOT EXISTS] name ..." -> the same object in the
// plain database; empty when the statement has another form
static QString inPlain(const QString& sql) {
    static const QRegularExpression head(
        QStringLiteral("^\\s*CREATE\\s+(?:(?:UNIQUE|VIRTUAL)\\s+)?(?:TABLE|INDEX|VIEW|TRIGGER)\\s+"
                       "(?:IF\\s+NOT\\s+EXISTS\\s+)?"),
        QRegularExpression::CaseInsensitiveOption);
    const QRegularExpressionMatch m = head.match(sql);
    if (!m.hasMatch())
        return QString();
    QString out = sql;
    out.insert(m.capturedEnd(), QStringLiteral("plain."));
    return out;
}

static bool exists(QSqlQuery& q, const QString& schema, const QString& name) {
    q.prepare(QStringLiteral("SELECT 1 FROM %1.sqlite_master WHERE name = ?").arg(schema));
    q.addBindValue(name);
    return q.exec() && q.next();
}

// Copies every table with its original definition (keys, defaults, types), then indexes, views and
// triggers (last, so that they do not fire while copying) into the plain file `dst`.
// A table whose definition does not work here keeps its data through CREATE TABLE AS.
static int exportPlain(QSqlQuery& q, const QString& dst) {
    QList<Object> objects;
    if (!q.exec(QStringLiteral("SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' "
                               "ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'index' THEN 1 WHEN 'view' THEN 2 ELSE 3 END, rowid")))
        return fail("list objects", q.lastError().text(), 4);
    while (q.next())
        objects.append({q.value(0).toString(), q.value(1).toString(), q.value(2).toString()});
    // the database opened with the key has tables; none means the list could not be read
    if (std::none_of(objects.begin(), objects.end(), [](const Object& o) { return o.type == QLatin1String("table"); }))
        return fail("list objects", QStringLiteral("no tables found"), 4);
    int userVersion = 0, applicationId = 0;
    if (q.exec(QStringLiteral("PRAGMA main.user_version")) && q.next())
        userVersion = q.value(0).toInt();
    if (q.exec(QStringLiteral("PRAGMA main.application_id")) && q.next())
        applicationId = q.value(0).toInt();

    QString attach = dst;
    attach.replace(QLatin1Char('\''), QStringLiteral("''"));
    if (!q.exec(QStringLiteral("ATTACH DATABASE '%1' AS plain KEY ''").arg(attach)))
        return fail("attach", q.lastError().text(), 4);
    if (!q.exec(QStringLiteral("BEGIN")))
        return fail("begin", q.lastError().text(), 4);

    int tables = 0, simplified = 0, others = 0, skipped = 0;
    for (const Object& o : objects) {
        if (o.type != QLatin1String("table"))
            continue;
        const QString n = quoted(o.name);
        if (exists(q, QStringLiteral("plain"), o.name))
            continue; // a shadow table made by a virtual table created before; filled through it
        const QString create = inPlain(o.sql);
        QString why; // the reason the original definition is not used, kept before any further statement
        bool copied = !create.isEmpty() && q.exec(create);
        if (!copied)
            why = create.isEmpty() ? QStringLiteral("unknown form of CREATE") : q.lastError().text();
        if (copied && !q.exec(QStringLiteral("INSERT INTO plain.%1 SELECT * FROM main.%1").arg(n))) {
            why = q.lastError().text();
            q.exec(QStringLiteral("DROP TABLE plain.%1").arg(n));
            copied = false;
        }
        if (!copied) {
            std::fprintf(stderr, "viberdb-unsee: %s: original definition not usable (%s), copied as plain columns\n",
                         o.name.toUtf8().constData(), why.toUtf8().constData());
            if (!q.exec(QStringLiteral("CREATE TABLE plain.%1 AS SELECT * FROM main.%1").arg(n)))
                return fail("copy table", o.name + QStringLiteral(": ") + q.lastError().text(), 4);
            ++simplified;
        }
        ++tables;
    }
    // AUTOINCREMENT counters
    if (exists(q, QStringLiteral("main"), QStringLiteral("sqlite_sequence")) &&
        exists(q, QStringLiteral("plain"), QStringLiteral("sqlite_sequence"))) {
        if (!q.exec(QStringLiteral("DELETE FROM plain.sqlite_sequence")) ||
            !q.exec(QStringLiteral("INSERT INTO plain.sqlite_sequence SELECT * FROM main.sqlite_sequence")))
            return fail("copy sqlite_sequence", q.lastError().text(), 4);
    }
    for (const Object& o : objects) {
        if (o.type == QLatin1String("table"))
            continue;
        const QString create = inPlain(o.sql);
        if (!create.isEmpty() && q.exec(create)) {
            ++others;
        } else {
            ++skipped;
            std::fprintf(stderr, "viberdb-unsee: %s %s not copied: %s\n", o.type.toUtf8().constData(),
                         o.name.toUtf8().constData(), q.lastError().text().toUtf8().constData());
        }
    }
    // PRAGMA values of the header, set before COMMIT so that they are part of the copy
    q.exec(QStringLiteral("PRAGMA plain.user_version = %1").arg(userVersion));
    q.exec(QStringLiteral("PRAGMA plain.application_id = %1").arg(applicationId));
    if (!q.exec(QStringLiteral("COMMIT")))
        return fail("commit", q.lastError().text(), 4);
    q.exec(QStringLiteral("DETACH DATABASE plain"));
    std::printf("exported %d tables (%d as plain columns), %d indexes, views and triggers (%d skipped)\n", tables,
                simplified, others, skipped);
    return 0;
}

// Removes the encryption of `db` in place: the WAL goes into the file first (a rekey works on the main
// file only), then SEE writes every page again without encryption. The result is the same database, page
// by page: schema, rowids, header values.
// The snapshot is a file of our own, made again on any failure: no journal and no syncs while the pages
// are rewritten (with a rollback journal every page is written twice and synced, many times slower).
static int decryptInPlace(QSqlQuery& q) {
    if (!q.exec(QStringLiteral("PRAGMA journal_mode=DELETE")) || !q.next())
        return fail("journal_mode", q.lastError().text(), 4);
    if (q.value(0).toString().compare(QStringLiteral("delete"), Qt::CaseInsensitive) != 0)
        return fail("journal_mode", QStringLiteral("still ") + q.value(0).toString(), 4);
    if (!q.exec(QStringLiteral("PRAGMA journal_mode=OFF")) || !q.exec(QStringLiteral("PRAGMA synchronous=OFF")))
        return fail("journal_mode", q.lastError().text(), 4);
    if (!q.exec(QStringLiteral("PRAGMA rekey=''")))
        return fail("rekey", q.lastError().text(), 4);
    std::printf("decrypted\n");
    return 0;
}

int main(int argc, char* argv[]) {
    const bool known = argc >= 3 && (!std::strcmp(argv[1], "check") || !std::strcmp(argv[1], "decrypt") ||
                                     (!std::strcmp(argv[1], "export") && argc >= 4));
    if (!known) {
        std::fprintf(stderr, "usage: VIBER_HEXKEY=<hex> %s check|decrypt|export <encrypted.db> [<plain.db>]\n",
                     argv[0]);
        return 2;
    }
    const char* key = std::getenv("VIBER_HEXKEY");
    if (!key || !*key) {
        std::fprintf(stderr, "viberdb-unsee: VIBER_HEXKEY is not set\n");
        return 2;
    }
    const bool doExport = !std::strcmp(argv[1], "export");
    const bool doDecrypt = !std::strcmp(argv[1], "decrypt");

    QCoreApplication app(argc, argv);
    // the arguments as Unicode (on Windows argv is in the ANSI code page: a Cyrillic path would break)
    const QStringList args = QCoreApplication::arguments();
    const QString src = args.value(2);
    {
        QSqlDatabase db = QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), QStringLiteral("see"));
        db.setDatabaseName(src);
        if (!db.open())
            return fail("open", db.lastError().text(), 3);
        QSqlQuery q(db);
        if (!q.exec(QStringLiteral("PRAGMA hexkey='%1'").arg(QString::fromLatin1(key))))
            return fail("hexkey", q.lastError().text(), 3);
        if (!q.exec(QStringLiteral("SELECT count(*) FROM sqlite_master")) || !q.next() || q.value(0).toInt() <= 0)
            return fail("key check", q.lastError().text().isEmpty() ? QStringLiteral("file is not a database")
                                                                     : q.lastError().text(), 3);
        const int objects = q.value(0).toInt();
        if (doDecrypt) {
            const int rc = decryptInPlace(q);
            if (rc)
                return rc;
        } else if (!doExport) {
            std::printf("ok %d\n", objects);
        } else {
            const QString dst = args.value(3);
            const int rc = exportPlain(q, dst);
            if (rc)
                return rc;
        }
        db.close();
    }
    QSqlDatabase::removeDatabase(QStringLiteral("see"));
    return 0;
}
