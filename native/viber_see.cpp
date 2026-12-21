// viber_see - opens a Viber Desktop database encrypted with SQLite SEE through the SQLite
// driver shipped with Viber (<viber>/plugins/sqldrivers/libqsqlite.so) and either checks a
// key or exports every table into a plain (unencrypted) SQLite file.
//
//   VIBER_HEXKEY=<hex> viber_see check  <encrypted.db>
//   VIBER_HEXKEY=<hex> viber_see export <encrypted.db> <plain.db>
//
// The key is taken from the environment so that it does not show up in the process list.
// The encrypted file is opened as given: callers pass a snapshot copy, never the live
// database of a running Viber.
// Exit codes: 0 ok, 2 usage, 3 wrong key or unreadable database, 4 export failed.

#include <QCoreApplication>
#include <QSqlDatabase>
#include <QSqlError>
#include <QSqlQuery>
#include <QStringList>

#include <cstdio>
#include <cstdlib>
#include <cstring>

static int fail(const char* what, const QString& detail, int code) {
    std::fprintf(stderr, "viber_see: %s: %s\n", what, detail.toUtf8().constData());
    return code;
}

int main(int argc, char* argv[]) {
    if (argc < 3 || (std::strcmp(argv[1], "check") && std::strcmp(argv[1], "export")) ||
        (!std::strcmp(argv[1], "export") && argc < 4)) {
        std::fprintf(stderr, "usage: VIBER_HEXKEY=<hex> %s check|export <encrypted.db> [<plain.db>]\n", argv[0]);
        return 2;
    }
    const char* key = std::getenv("VIBER_HEXKEY");
    if (!key || !*key) {
        std::fprintf(stderr, "viber_see: VIBER_HEXKEY is not set\n");
        return 2;
    }
    const bool doExport = !std::strcmp(argv[1], "export");
    const QString src = QString::fromLocal8Bit(argv[2]);

    QCoreApplication app(argc, argv);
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
        if (!doExport) {
            std::printf("ok %d\n", objects);
        } else {
            const QString dst = QString::fromLocal8Bit(argv[3]);
            QStringList tables, indexes;
            q.exec(QStringLiteral("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'"));
            while (q.next())
                tables << q.value(0).toString();
            q.exec(QStringLiteral("SELECT sql FROM sqlite_master WHERE type='index' AND sql IS NOT NULL"));
            while (q.next())
                indexes << q.value(0).toString();
            QString attach = dst;
            attach.replace(QLatin1Char('\''), QStringLiteral("''"));
            if (!q.exec(QStringLiteral("ATTACH DATABASE '%1' AS plain KEY ''").arg(attach)))
                return fail("attach", q.lastError().text(), 4);
            if (!q.exec(QStringLiteral("BEGIN")))
                return fail("begin", q.lastError().text(), 4);
            for (const QString& t : tables) {
                QString n = t;
                n.replace(QLatin1Char('"'), QStringLiteral("\"\""));
                if (!q.exec(QStringLiteral("CREATE TABLE plain.\"%1\" AS SELECT * FROM main.\"%1\"").arg(n)))
                    return fail("copy table", t + QStringLiteral(": ") + q.lastError().text(), 4);
            }
            int copiedIdx = 0;
            for (QString sql : indexes) {
                // "CREATE [UNIQUE] INDEX name ON table(...)" -> same index in the plain database
                const int on = sql.indexOf(QStringLiteral(" INDEX "), 0, Qt::CaseInsensitive);
                if (on < 0)
                    continue;
                sql.insert(on + 7, QStringLiteral("plain."));
                if (q.exec(sql))
                    ++copiedIdx;
            }
            if (!q.exec(QStringLiteral("COMMIT")))
                return fail("commit", q.lastError().text(), 4);
            q.exec(QStringLiteral("DETACH DATABASE plain"));
            std::printf("exported %lld tables, %d indexes\n", static_cast<long long>(tables.size()), copiedIdx);
        }
        db.close();
    }
    QSqlDatabase::removeDatabase(QStringLiteral("see"));
    return 0;
}
