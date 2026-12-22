# Specification Quality Checklist: Резервная копия истории

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs) - формат SQLite и таблица пометок названы сознательно: это обещание владельцу, что историю откроет любая программа, а не выбор реализации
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
- [x] Scope is clearly bounded
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] No implementation details leak into specification

## Notes

- Зависит от 001 (собственная расшифровка, кэш, `--plain`).
- Решения владельца 2026-12-22 (Clarifications): общее правило удалений (FR-022, пометка - FR-023), общее правило `--force` (FR-012), общее правило читающих команд для `--backup` (FR-003, исключения - FR-004).
- Таблица пометок `ViberdbDeleted` и поля `deleted_in_viber`, `deleted_for` описаны в `docs/{en,ru}/schema.md`; ими пользуются 003, 004, 012.
- FR-018 (viberdb внутри снимка) - ответ на исходную потерю: снимок читается и тогда, когда поддержку старой версии Viber уже убрали, а релизы недоступны.
- Проверить: SC-002 (10 с, 1 МБ) и SC-007 - оценки, на профиле владельца; деление файлов между снимками на ext4, APFS и NTFS; хранит ли профиль версию Viber на всех платформах (FR-017).
