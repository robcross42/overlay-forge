# Contributing

Use an accepted issue with objective, scope, risks, acceptance criteria, dependencies and validation expectations. Work from main on feat/<issue>-description, fix/, docs/, chore/ or release/<version>. Follow [delivery governance](docs/governance/DELIVERY.md).

Use Node 24+ and stable Rust/MSVC. Run the [validation matrix](docs/VALIDATION.md), update documentation and CHANGELOG.md, then open a focused PR. Record migration, security, rollback and known limitations. A documented solo-maintainer self-review is acceptable; do not invent independent review. Squash merge after CI passes and delete the branch.

All examples and tests must be synthetic. Do not attach private inventory or credentials to an issue, PR, fixture or workflow log. New providers require verified access, bounded requests, error/cancellation tests and data-sharing documentation.
