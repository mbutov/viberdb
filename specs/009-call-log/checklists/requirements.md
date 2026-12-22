# Specification Quality Checklist: Журнал звонков

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [ ] No implementation details (languages, frameworks, APIs) - в Assumptions описано, как Viber хранит звонки в 27.x и 29.x: это ограничение среды, а не выбор реализации
- [x] Focused on user value and business needs
- [ ] Written for non-technical stakeholders - имена команд, параметров и полей записей приведены сознательно: это интерфейс программы для людей и агентов (конституция, принцип V)
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain - маркер FR-006 снят: решено по тестовым звонкам 2026-12-23 (Clarifications)
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria - FR-006 проверяется SC-001; коды, не проверенные на данных, в слова не переводятся (FR-007)
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [ ] No implementation details leak into specification - см. первый пункт

## Notes

- Решения (Clarifications): `--with` для собеседника, `--summary --by with|chat|month|year`, `--direction incoming|outgoing`, поле `kind` вместо `group`, обновление звонка - событие `edited` с `edit_of`, номера только с `--phones`, работа с `--backup`, `--plain` и как инструмент MCP по общему правилу.
- FR-006 - решено по тестовым звонкам 2026-12-23: 29.9.2 (Windows) не различает вид и исход, только направление и длительность; 27.3 - статус 6 = входящий пропущенный. Остальные коды 27.x и запись 29.7 на Linux/macOS проверяются до плана; непроверенные коды не переводятся в слова (FR-007).
- Проверить также: есть ли в базе звонки, принятые и сделанные только на телефоне; меняет ли Viber запись звонка после его завершения (User Story 4, сценарий 3).
- FR-008 меняет вывод `messages`, `watch`, `events`, `stats` на 27.x (появляются звонки).
- Зависит от 005 (выбор контакта по номеру в любой записи, `--phones`), 007 (звонки в счёте сообщений) и 013 (событие `edited` для звонка).
