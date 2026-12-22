# Specification Quality Checklist: Экспорт адресной книги

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [ ] No implementation details (languages, frameworks, APIs) - в Assumptions названы столбцы базы Viber (`Contact.Name`, `ClientName` и другие): это источник данных, от которого зависит состав полей, а не выбор реализации
- [x] Focused on user value and business needs
- [x] Written for non-technical stakeholders
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain - вопросы решены, см. Clarifications
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded - поля, которых нет в базе Viber, и шаблоны CSV Google/Outlook вне функции
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] No implementation details leak into specification

## Notes

- Решения (Clarifications): по умолчанию только адресная книга, все известные - `--all-known`; общее правило `--force` (FR-008); номера людей не из адресной книги - только с `--phones` (FR-012); имена полей `client_name`, `birthday`, `in_address_book`; вывода файла в stdout нет (FR-013 снято); экспорт работает с `--backup`, фото из аватаров копии (FR-014).
- Версия vCard 3.0 указана как требование совместимости с программами импорта.
- Проверено на живых профилях 2026-12-23 (Linux и Windows): фото контакта - `Avatars/<DownloadID>`, день рождения `YYYY-MM-DD` примерно у 10% контактов (Assumptions). Проверить: то же на macOS; смысл признака адресной книги.
- Какие программы при повторном импорте обновляют карточки по идентификатору, а не создают дубли, не проверено; SC-002 поэтому проверяет только постоянство файла и идентификаторов.
