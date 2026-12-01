# Changelog

All notable changes to `spatie-laravel-analytics` will be documented in this file.

## Unreleased

- Add an opt-in package-tools provider with environment-backed config and lazy client resolution.
- Add fluent query options while retaining direct field access.
- Replace string configuration/report failures with `ConfigurationError` and `ReportError`; add a separate clock error.
- Avoid copying decoded dimension strings and cloning configuration during client construction.
- Make zero cache lifetime skip cache-store resolution.
- Rewrite setup and usage guides as task lists with executable examples; enable selected pedantic Clippy checks.
- Rename the Cargo package to `spatie-laravel-analytics`, retaining `spatie_analytics` imports.
- Add visitors by page title and date, browsers, operating systems, and user types.
- Add custom and realtime queries, filters, sorting, and typed custom report values.
- Add native environment-backed config sections and credential storage disks.
- Add property switching without rebuilding authentication.
- Add typed GA4 daily, period-total, page, referrer, and country reports.
- Add service-account OAuth authentication and explicit error handling.
- Add pagination and optional real framework report caching.
