# Specification Quality Checklist: Добавление других источников в копию

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs)
- [x] Focused on user value and business needs
- [ ] Written for non-technical stakeholders - правила опознания (токен чата, идентификатор участника) требуют знания данных Viber; без них правила расхождений не проверить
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

- Зависит от 001 и 002: добавление источников - режим `backup` (`backup DIR --add`), результат - обычная копия 002.
- Решения (Clarifications): один вид копии, команды `merge` нет (FR-001, FR-012; сняты FR-003, FR-013, FR-014, FR-017, FR-019 - FR-022); общее правило удалений (FR-009); сообщения только из добавленных источников не помечаются удалёнными при обновлении из профиля (FR-023); ключ и идентификатор машины для каждого источника (FR-018).
- Решено: время сообщения при расхождении часов (FR-010).
- Решено: история в последней доступной схеме (002, FR-026); аккаунты вливаются каждый в свой, не сливаются (FR-004, 002 FR-027).
- Решено: US2 (один номер на нескольких машинах) - случай владельца, P2.
- Проверено на живых профилях 2026-12-23: токен сообщения одинаков на устройствах, у личных чатов токен чата пуст - личный чат опознаётся по собеседнику (FR-006). Проверить на профиле владельца: SC-004 (2 мин) - оценка.
