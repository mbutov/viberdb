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

- [ ] No [NEEDS CLARIFICATION] markers remain - два маркера: смысл кодов ролей (FR-007), хранит ли база входы и выходы (FR-009)
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [ ] Scope is clearly bounded - User Story 4 остаётся или исключается по ответу на FR-009
- [x] Dependencies and assumptions identified

## Feature Readiness

- [ ] All functional requirements have clear acceptance criteria - FR-007 и FR-009 ждут проверки на живых профилях
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [ ] No implementation details leak into specification - см. первый пункт

## Notes

- Решено: номера участников не из адресной книги - только с `--phones` (FR-003, общее правило 005 FR-019); авторы вне списка участников - `is_member: false` (FR-005).
- FR-007 и FR-009 - вопросы о данных, а не о выборе: ответ даёт проверка на живом профиле (тестовая группа, известные администраторы, добавление и удаление участника) на 27.x и 29.x до плана.
- Проверить также: остаётся ли вышедший участник в `ChatRelation`; есть ли `PGRole` в 29.x; смысл `PGType` у сообществ и каналов.
- User Story 1 и 2 не зависят от маркеров и могут идти в план первыми.
- Зависит от 005 (выбор контакта по номеру в любой записи, `--phones`) и 007 (правила счёта сообщений).
- Решено: копия замечает изменения состава групп и хранит вышедших (FR-013 - FR-015, 002 FR-029).
