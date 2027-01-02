---
name: security-scan
description: Check the security of a site the user owns with the Security Scan plugin, read what it found, and help fix it.
---
# Security scan

- **What was found**: call `security_scan_findings`. Start with the most severe. Say what each one means in plain words and how to fix it, from `detail` and `note`.
- **Starting a check**: find the target in `security_scan_findings`. When it is missing, call `security_scan_edit` with `add_target`. Then call it with `scan`. The user sees a card for each: do not ask the same thing in the conversation. When the user says no, stop there.
- **Which check**: `passive` for forgotten subdomains of a domain, `web` for exposed files, keys and settings.
- **After a scan started**: it takes minutes. Say so and read the findings later, when the user asks.
- **Never call a site safe**: a scan covers only what it looks for, and a scan with status `failed` found nothing out. Say why it failed.
- **After a fix**: scan again with the same level. Keep what worked with `note`.
- Only for sites the user owns or may test. Do not exploit a finding.
