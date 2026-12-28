// The texts of the interface in English and Russian (spec 022 FR-012); the language of the browser, or the one
// the owner chose.
const TEXTS = {
  en: {
    search_placeholder: "Search all messages", search_button: "Search", filter_placeholder: "Find a chat by name or phone",
    all_chats: "also chats without messages", chats: "Chats", welcome_title: "Your Viber history",
    welcome_text: "Choose a chat on the left or search all messages above. Nothing here is sent anywhere: the server runs on this computer and only reads.",
    back: "Back", loading: "Loading...", older: "Older messages", newer: "Newer messages", jump_down: "New messages below",
    messages_n: "messages", members_n: "members", edited: "edited", forwarded: "forwarded",
    deleted_in_viber: "deleted in Viber", deleted_for: "for", deleted_message: "The message was deleted",
    file_missing: "The file is not on this computer", open_file: "Open", sticker: "Sticker", call: "Call",
    call_in: "incoming", call_out: "outgoing", duration: "duration", pin: "Pinned a message", service: "Service message",
    reaction_by: "reaction:", no_results: "Nothing found", more_results: "More results", results: "results",
    error: "Something went wrong:", search_error: "The search could not run:", me: "me",
    kind_direct: "direct", kind_group: "group", kind_community: "community", unknown_type: "message",
    f_chat: "chat", f_kind: "kind", f_from: "from", f_type: "types", f_deleted: "deleted only", f_since: "since",
    f_until: "until", date_format: "YYYY-MM-DD", date_invalid: "A date like 2025-03-31 or 31.03.2025", date_pick: "Choose a date", date_prev: "Previous month", date_next: "Next month", date_today: "Today", date_clear: "Clear",
    f_word: "whole words", f_regex: "regular expression", f_forms: "any form of the words",
    f_fuzzy: "with typos", f_meta: "also metadata", f_limit: "at most", any: "any",
    site: "viberdb site", update_out: "Version {new} of viberdb is out (this is {old}).", update_button: "Update",
    update_npm: "Update it with npm:", update_confirm: "Download viberdb {new}, check its sha256 and replace this program? The page reloads when the new version runs.",
    outcome_connected: "connected", outcome_not_connected: "not connected", outcome_answered_elsewhere: "answered on another device",
    state_title: "Your backup copy", copy_updated: "The copy was updated", kept_deleted: "deleted in Viber and kept here",
    files_n: "files", copy_behind: "The copy is more than a day behind Viber.", no_copy: "There is no backup copy yet. Keep one up to date with:",
    service_running: "The backup service is running.", service_stopped: "The backup service is not running. Start it with:",
    export: "Export", download: "Download the archive",
    export_hint: "Pages that open in a browser without viberdb, the files and JSON Lines, as viberdb export writes them.",
    updating: "Updating...", restarting: "Updated to {new}; starting it...", update_failed: "The update failed:",
  },
  ru: {
    search_placeholder: "Поиск по всем сообщениям", search_button: "Найти", filter_placeholder: "Найти чат по имени или телефону",
    all_chats: "и чаты без сообщений", chats: "Чаты", welcome_title: "Ваша история Viber",
    welcome_text: "Выберите чат слева или найдите сообщения поиском сверху. Отсюда ничего никуда не уходит: сервер работает на этом компьютере и только читает.",
    back: "Назад", loading: "Загрузка...", older: "Раньше", newer: "Позже", jump_down: "Новые сообщения внизу",
    messages_n: "сообщ.", members_n: "участн.", edited: "изменено", forwarded: "переслано",
    deleted_in_viber: "удалено в Viber", deleted_for: "для", deleted_message: "Сообщение удалено",
    file_missing: "Файла нет на этом компьютере", open_file: "Открыть", sticker: "Стикер", call: "Звонок",
    call_in: "входящий", call_out: "исходящий", duration: "длительность", pin: "Закрепил сообщение", service: "Служебное сообщение",
    reaction_by: "реакция:", no_results: "Ничего не найдено", more_results: "Ещё", results: "найдено",
    error: "Что-то пошло не так:", search_error: "Поиск не выполнен:", me: "я",
    kind_direct: "личный", kind_group: "группа", kind_community: "сообщество", unknown_type: "сообщение",
    f_chat: "чат", f_kind: "вид", f_from: "автор", f_type: "типы", f_deleted: "только удалённые", f_since: "с",
    f_until: "по", date_format: "ДД.ММ.ГГГГ", date_invalid: "Дата вида 31.03.2025 или 2025-03-31", date_pick: "Выбор даты", date_prev: "Предыдущий месяц", date_next: "Следующий месяц", date_today: "Сегодня", date_clear: "Очистить",
    f_word: "целые слова", f_regex: "регулярное выражение", f_forms: "любые формы слов",
    f_fuzzy: "с опечатками", f_meta: "и метаданные", f_limit: "не больше", any: "любой",
    site: "сайт viberdb", update_out: "Вышла версия viberdb {new} (у вас {old}).", update_button: "Обновить",
    update_npm: "Обновите через npm:", update_confirm: "Скачать viberdb {new}, проверить sha256 и заменить эту программу? Страница перезагрузится, когда запустится новая версия.",
    outcome_connected: "состоялся", outcome_not_connected: "не состоялся", outcome_answered_elsewhere: "принят на другом устройстве",
    state_title: "Ваша резервная копия", copy_updated: "Копия обновлена", kept_deleted: "удалённых в Viber сохранено",
    files_n: "файлов", copy_behind: "Копия отстаёт от Viber больше чем на сутки.", no_copy: "Резервной копии пока нет. Поддерживать её можно так:",
    service_running: "Служба бэкапа работает.", service_stopped: "Служба бэкапа не работает. Запустить:",
    export: "Выгрузить", download: "Скачать архив",
    export_hint: "Страницы, которые открываются в браузере без viberdb, файлы и JSON Lines - как пишет viberdb export.",
    updating: "Обновление...", restarting: "Обновлено до {new}; запускается...", update_failed: "Обновить не удалось:",
  },
};

/// The chosen language is kept in a cookie (no secret in it): cookies of 127.0.0.1 are shared by every port, so
/// the choice outlives a server on a port the system gave.
const LANG_COOKIE = "viberdb_lang";
const chosen = (/(?:^|;\s*)viberdb_lang=(\w+)/.exec(document.cookie) || [])[1];

let lang = chosen
  || ((navigator.languages || [navigator.language || "en"]).some((l) => String(l).toLowerCase().startsWith("ru")) ? "ru" : "en");

/// The text of `key`, with `{name}` replaced by the values of `vars`.
export function t(key, vars = {}) {
  const text = (TEXTS[lang] && TEXTS[lang][key]) || TEXTS.en[key] || key;
  return text.replace(/\{(\w+)\}/g, (all, name) => (name in vars ? String(vars[name]) : all));
}

export function language() {
  return lang;
}

/// Sets the language and the texts of the elements that name a key; `remember` when the owner chose it.
export function setLanguage(l, remember = false) {
  lang = TEXTS[l] ? l : "en";
  if (remember) document.cookie = LANG_COOKIE + "=" + lang + "; Max-Age=31536000; Path=/; SameSite=Strict";
  document.documentElement.lang = lang;
  for (const e of document.querySelectorAll("[data-i18n]")) e.textContent = t(e.dataset.i18n);
  for (const e of document.querySelectorAll("[data-i18n-placeholder]")) e.placeholder = t(e.dataset.i18nPlaceholder);
  for (const e of document.querySelectorAll("[data-i18n-label]")) e.setAttribute("aria-label", t(e.dataset.i18nLabel));
}
