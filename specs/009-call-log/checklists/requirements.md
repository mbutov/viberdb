# Specification Quality Checklist: Журнал звонков

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [ ] No implementation details (languages, frameworks, APIs) - в Assumptions описано, как Viber хранит звонки в 27.x и 29.x: это ограничение среды, а не выбор реализации
- [x] Focused on user value and business needs
- [ ] Written for non-technical stakeholders - имена команды, параметров и полей приведены сознательно: интерфейс для людей и агентов (конституция, принцип V)
- [x] All mandatory sections completed

## Requirement Completeness

- [ ] No [NEEDS CLARIFICATION] markers remain - один маркер: коды вида и исхода звонка и единицы длительности (FR-006)
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded
- [x] Dependencies and assumptions identified

## Feature Readiness

- [ ] All functional requirements have clear acceptance criteria - FR-006 ждёт проверки кодов на живых профилях
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [ ] No implementation details leak into specification - см. первый пункт

## Notes

- FR-006 - вопрос о данных: ответ даёт серия тестовых звонков на 27.x (Linux) и 29.x (Mac mini или виртуалка Windows) до плана; пока ответа нет, всё выводится как `mediaN` и `statusN` (FR-007).
- FR-008 меняет вывод `messages`, `watch`, `events`, `stats` на 27.x (появляются звонки); это совместимое изменение, но его надо описать в `changes.md`.
- Зависит от 005 (выбор контакта по номеру в любой записи) и 007 (звонки в счёте сообщений).
