# Specification Quality Checklist: Состав групп

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [ ] No implementation details (languages, frameworks, APIs) - в Assumptions перечислены таблицы и столбцы базы Viber: это ограничение среды (что хранит Viber), а не выбор реализации
- [x] Focused on user value and business needs
- [ ] Written for non-technical stakeholders - имена команд, параметров, полей и таблиц Viber приведены сознательно: интерфейс для людей и агентов и границы того, что можно показать
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain - маркеры FR-007 и FR-009 сняты: решено по живым профилям 2026-12-23 (Clarifications)
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded - User Story 4 остаётся: Viber хранит события состава (FR-009)
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [ ] No implementation details leak into specification - см. первый пункт

## Notes

- Решено: номера участников не из адресной книги - только с `--phones` (FR-003, общее правило 005 FR-019); авторы вне списка участников - `is_member: false` (FR-005).
- FR-007 и FR-009 решены по живым профилям 2026-12-23: коды ролей - по перечислению в бинарнике и данным (уверенность средняя), события состава - служебные сообщения 66, 67, 69, 77; вышедший и удалённый участник пропадает из `ChatRelation`; `PGRole` в 29.x тот же.
- Проверить при реализации: добавление, удаление и выход участника в тестовой группе (коды 67 и 65 - по одному случаю); смысл `PGType` у сообществ и каналов.
- Зависит от 005 (выбор контакта по номеру в любой записи, `--phones`) и 007 (правила счёта сообщений).
- Решено: копия замечает изменения состава групп и хранит вышедших (FR-013 - FR-015, 002 FR-029).
