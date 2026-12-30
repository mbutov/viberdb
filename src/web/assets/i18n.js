// The texts of the interface in English and Russian (spec 022 FR-012); the language of the browser, or the one
// the owner chose.
const TEXTS = {
  en: {
    search_placeholder: "Search all messages", search_button: "Search", filter_placeholder: "Find a chat by name or phone",
    all_chats: "also chats without messages", chats: "Chats", welcome_title: "Your Viber history",
    welcome_text: "Choose a chat on the left or search all messages above. Nothing here is sent anywhere: the server runs on this computer and only reads.",
    back: "Back", loading: "Loading...", older: "Older messages", newer: "Newer messages", jump_down: "New messages below",
    messages_n: "messages", messages_n_1: "message", members_n: "members", members_n_1: "member", edited: "edited", forwarded: "forwarded",
    deleted_in_viber: "deleted in Viber", deleted_for_me: "for me", deleted_for_everyone: "for everyone", deleted_message: "The message was deleted",
    file_missing: "The file is not on this computer", open_file: "Open", sticker: "Sticker", call: "Call",
    call_in: "incoming", call_out: "outgoing", duration: "duration", pin: "Pinned a message", service: "Service message",
    reaction_by: "reaction:", no_results: "Nothing found", more_results: "More results", results_cut: "Shown {shown} of {total}. The filter \"at most\" sets how many are shown.", results: "results",
    error: "Something went wrong:", search_error: "The search could not run:", check_regex: "Check the regular expression.", check_names: "Check the filters \"chat\" and \"from\": an id, a name or a phone.", check_types: "Check the types: photo, video, file, link, voice, text, separated by commas.", me: "me",
    kind_direct: "direct", kind_group: "group", kind_community: "community", unknown_type: "message",
    f_chat: "chat", f_kind: "kind", f_from: "from", f_type: "types", f_deleted: "deleted only", f_since: "since",
    close: "Close", person: "Contact", in_viber: "Name in Viber", phone: "Phone", birthday: "Birthday",
    address_book: "In the address book", yes: "yes", no: "no", contact_id: "Contact id", their_messages: "Their messages",
    calls_n: "Calls", incoming: "incoming", outgoing: "outgoing", missed: "missed", last_call: "Last call",
    chats_with: "Chats with them ({n})", kept_avatars: "Earlier avatars in the backup copy: {n}", avatar_of: "Avatar of {date}", avatar_now: "The avatar now", avatar_saved: "The last avatar saved, of {date}", full_size: "Show in full size",
    photo_size: "{w} x {h} px", photo_file: "Open the file", photo_newer: "Newer", photo_older: "Older",
    vcard_file: "Download the vCard", contacts: "Address book", contacts_find: "Find by name or phone",
    contacts_all: "everyone Viber knows", contacts_vcard: "Download vCard", contacts_csv: "Download CSV", contacts_photos: "with photos (vCard)",
    contacts_n: "Contacts: {n}", contacts_no_phone: "without a phone (not in the vCard): {n}",
    open_card: "The card of the person", open_members: "The members", members: "members", also_former: "also former",
    joins_leaves: "joins and leaves", no_members: "No members.", no_changes: "No joins or leaves in the history.",
    more_members: "Only the first 1000 are shown.", last_at: "last {time}", by_whom: "by {name}",
    noticed: "noticed by the backup copy", action_joined: "Joined", action_left: "Left", action_removed: "Removed",
    role_admin: "admin", role_watcher: "subscriber", role_limited: "limited", role_former: "former", role_member: "member",
    f_until: "until", date_format: "YYYY-MM-DD", date_invalid: "A date like 2025-03-31 or 31.03.2025", date_pick: "Choose a date", date_prev: "Previous month", date_next: "Next month", date_today: "Today", date_clear: "Clear",
    f_word: "whole words", f_regex: "regular expression", f_forms: "any form of the words",
    f_fuzzy: "with typos", f_meta: "also metadata", f_limit: "at most", any: "any",
    site: "viberdb site", changes: "What is new in the versions", update_out: "Version {new} of viberdb is out (this is {old}).", update_button: "Update",
    update_npm: "Update it with npm:", update_confirm: "Download viberdb {new}, check its sha256 and replace this program? The page reloads when the new version runs.",
    outcome_connected: "connected", outcome_not_connected: "not connected", outcome_answered_elsewhere: "answered on another device",
    state_title: "Your backup copy", copy_updated: "The copy was updated", kept_deleted: "deleted in Viber and kept here",
    files_n: "files", files_n_1: "file", copy_behind: "The copy is more than a day behind Viber.", no_copy: "There is no backup copy yet. Keep one up to date with:",
    service_running: "The backup service is running.", service_stopped: "The backup service is not running. Start it with:",
    export: "Export", download: "Download the archive",
    pt_photo: "photo", pt_video: "video", pt_sticker: "sticker", pt_location: "location", pt_voice: "voice message",
    pt_formatted: "message", pt_link: "link", pt_contact: "contact", pt_file: "file", pt_pin: "pinned message",
    pt_deleted: "deleted message", pt_service: "service message", pt_call: "call", pt_type0: "empty community post", no_messages: "No messages in this chat.", no_chat: "There is no such chat in this history.",
    unknown_kind: "A message viberdb does not know ({type})",
    pick_chats: "Export several chats", pick_cancel: "Cancel", pick_next: "Next", picked_n: "Chosen: {n}",
    export_chats: "Export of chats ({n})", pick_hint: "Tick the chats in the list of chats.",
    export_hint: "Pages that open in a browser without viberdb, the files and JSON Lines, as viberdb export writes them.",
    export_open: "Preparing the export: opening the history...", export_messages_read: "Preparing the export: chat {chat} of {chats}, reading the messages...",
    export_messages: "Preparing the export: chat {chat} of {chats}, messages {done} of {of}, files {files}...",
    export_pages: "Preparing the export: chat {chat} of {chats}, writing the pages of {of} messages, files {files}...",
    export_download: "The archive is being downloaded: files {done} of {of}...", export_done: "The archive is downloaded.",
    export_stopped: "The export was stopped.", export_cancel: "Cancel the export", export_failed: "The export failed:", export_lost: "the server does not answer",
    updating: "Updating...", restarting: "Updated to {new}; starting it...", update_failed: "The update failed:",
  },
  ru: {
    search_placeholder: "Поиск по всем сообщениям", search_button: "Найти", filter_placeholder: "Найти чат по имени или телефону",
    all_chats: "и чаты без сообщений", chats: "Чаты", welcome_title: "Ваша история Viber",
    welcome_text: "Выберите чат слева или найдите сообщения поиском сверху. Отсюда ничего никуда не уходит: сервер работает на этом компьютере и только читает.",
    back: "Назад", loading: "Загрузка...", older: "Раньше", newer: "Позже", jump_down: "Новые сообщения внизу",
    messages_n: "сообщ.", messages_n_1: "сообщ.", members_n: "участн.", members_n_1: "участн.", edited: "изменено", forwarded: "переслано",
    deleted_in_viber: "удалено в Viber", deleted_for_me: "для меня", deleted_for_everyone: "для всех", deleted_message: "Сообщение удалено",
    file_missing: "Файла нет на этом компьютере", open_file: "Открыть", sticker: "Стикер", call: "Звонок",
    call_in: "входящий", call_out: "исходящий", duration: "длительность", pin: "Закрепил сообщение", service: "Служебное сообщение",
    reaction_by: "реакция:", no_results: "Ничего не найдено", more_results: "Ещё", results_cut: "Показано {shown} из {total}. Сколько показывать, задаёт фильтр \"не больше\".", results: "найдено",
    error: "Что-то пошло не так:", search_error: "Поиск не выполнен:", check_regex: "Проверьте регулярное выражение.", check_names: "Проверьте фильтры \"чат\" и \"автор\": номер, имя или телефон.", check_types: "Проверьте типы: photo, video, file, link, voice, text через запятую.", me: "я",
    kind_direct: "личный", kind_group: "группа", kind_community: "сообщество", unknown_type: "сообщение",
    f_chat: "чат", f_kind: "вид", f_from: "автор", f_type: "типы", f_deleted: "только удалённые", f_since: "с",
    close: "Закрыть", person: "Контакт", in_viber: "Имя в Viber", phone: "Телефон", birthday: "День рождения",
    address_book: "В адресной книге", yes: "да", no: "нет", contact_id: "Номер контакта", their_messages: "Сообщения контакта",
    calls_n: "Звонки", incoming: "входящих", outgoing: "исходящих", missed: "пропущенных", last_call: "Последний звонок",
    chats_with: "Общие чаты ({n})", kept_avatars: "Прежние аватары в резервной копии: {n}", avatar_of: "Аватар от {date}", avatar_now: "Текущий аватар", avatar_saved: "Последний сохранённый аватар, от {date}", full_size: "Показать в полном размере",
    photo_size: "{w} x {h} пикс.", photo_file: "Открыть файл", photo_newer: "Новее", photo_older: "Старее",
    vcard_file: "Скачать vCard", contacts: "Адресная книга", contacts_find: "Найти по имени или телефону",
    contacts_all: "все, кого знает Viber", contacts_vcard: "Скачать vCard", contacts_csv: "Скачать CSV", contacts_photos: "с фото (vCard)",
    contacts_n: "Контактов: {n}", contacts_no_phone: "без телефона (в vCard не попадут): {n}",
    open_card: "Карточка человека", open_members: "Участники", members: "участники", also_former: "и бывшие",
    joins_leaves: "входы и выходы", no_members: "Участников нет.", no_changes: "Входов и выходов в истории нет.",
    more_members: "Показаны первые 1000.", last_at: "последнее {time}", by_whom: "кем: {name}",
    noticed: "замечено резервной копией", action_joined: "Вход", action_left: "Выход", action_removed: "Удаление",
    role_admin: "админ", role_watcher: "подписчик", role_limited: "ограничен", role_former: "бывший", role_member: "участник",
    f_until: "по", date_format: "ДД.ММ.ГГГГ", date_invalid: "Дата вида 31.03.2025 или 2025-03-31", date_pick: "Выбор даты", date_prev: "Предыдущий месяц", date_next: "Следующий месяц", date_today: "Сегодня", date_clear: "Очистить",
    f_word: "целые слова", f_regex: "регулярное выражение", f_forms: "любые формы слов",
    f_fuzzy: "с опечатками", f_meta: "и метаданные", f_limit: "не больше", any: "любой",
    site: "сайт viberdb", changes: "Что нового в версиях", update_out: "Вышла версия viberdb {new} (у вас {old}).", update_button: "Обновить",
    update_npm: "Обновите через npm:", update_confirm: "Скачать viberdb {new}, проверить sha256 и заменить эту программу? Страница перезагрузится, когда запустится новая версия.",
    outcome_connected: "состоялся", outcome_not_connected: "не состоялся", outcome_answered_elsewhere: "принят на другом устройстве",
    state_title: "Ваша резервная копия", copy_updated: "Копия обновлена", kept_deleted: "удалённых в Viber сохранено",
    files_n: "файлов", files_n_1: "файл", copy_behind: "Копия отстаёт от Viber больше чем на сутки.", no_copy: "Резервной копии пока нет. Поддерживать её можно так:",
    service_running: "Служба бэкапа работает.", service_stopped: "Служба бэкапа не работает. Запустить:",
    export: "Выгрузить", download: "Скачать архив",
    pt_photo: "фото", pt_video: "видео", pt_sticker: "стикер", pt_location: "место", pt_voice: "голосовое",
    pt_formatted: "сообщение", pt_link: "ссылка", pt_contact: "контакт", pt_file: "файл", pt_pin: "закреплённое сообщение",
    pt_deleted: "удалённое сообщение", pt_service: "служебное сообщение", pt_call: "звонок", pt_type0: "пустая запись сообщества", no_messages: "В этом чате нет сообщений.", no_chat: "Такого чата в этой истории нет.",
    unknown_kind: "Сообщение неизвестного вида ({type})",
    pick_chats: "Выгрузить несколько чатов", pick_cancel: "Отмена", pick_next: "Далее", picked_n: "Выбрано: {n}",
    export_chats: "Выгрузка чатов ({n})", pick_hint: "Отметьте чаты в списке чатов.",
    export_hint: "Страницы, которые открываются в браузере без viberdb, файлы и JSON Lines - как пишет viberdb export.",
    export_open: "Выгрузка готовится: открывается история...", export_messages_read: "Выгрузка готовится: чат {chat} из {chats}, читаются сообщения...",
    export_messages: "Выгрузка готовится: чат {chat} из {chats}, сообщений {done} из {of}, файлов {files}...",
    export_pages: "Выгрузка готовится: чат {chat} из {chats}, пишутся страницы, сообщений {of}, файлов {files}...",
    export_download: "Архив скачивается: файлов {done} из {of}...", export_done: "Архив скачан.",
    export_stopped: "Выгрузка остановлена.", export_cancel: "Отменить выгрузку", export_failed: "Выгрузить не удалось:", export_lost: "сервер не отвечает",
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

/// "N messages": the number with the word of `key`, of `key_1` for one.
export function tn(n, key) {
  return n + " " + t(Number(n) === 1 ? key + "_1" : key);
}

/// A text as it is compared, the case and "ё" folded; as long as it was.
export function fold(text) {
  return String(text).replace(/./gsu, (c) => {
    const low = c.toLowerCase();
    return low.length === c.length ? low.replace("ё", "е") : c;
  });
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
