---
title: Introduction
weight: 1
---

- Retrieve Google Analytics data using the GA4 Data API, with typed counts and dates.
- Authenticate with an explicit service account, never a developer's local Google login.
- Register with package-tools or construct a client directly. Run reports inside a Laravel application scope; native HTTP fakes intercept both OAuth and report requests.

```rust
# fn main() -> Result<(), spatie_analytics::Error> {
use spatie_analytics::{Date, Period};

let today: Date = "2026-11-30".parse().unwrap();
let period = Period::days(30, today)?;

assert_eq!(period.start_date().to_string(), "2026-10-31");
assert_eq!(period.end_date(), today);
# Ok(())
# }
```

Continue with [installation](installation-and-setup.md) and [usage](usage.md).
