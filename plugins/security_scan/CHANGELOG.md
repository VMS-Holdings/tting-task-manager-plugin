# Changelog

## 0.1.0

- Check your own sites with the open source scanner [BBOT](https://github.com/blacklanternsecurity/bbot) by Black Lantern Security (AGPL-3.0). You install BBOT yourself; the plugin runs it. macOS and Linux.
- Two checks: public records without visiting the site, and a basic web check. Neither sends attacks. A site is added only after you confirm that you own it or may test it.
- Findings are listed by severity with what the scanner saw. Secrets are masked. AI explains how to fix them, and one click makes a task.
- Scanning again moves what is fixed to "No longer seen". A scan that did not finish, or a site that did not answer, is never shown as safe.
- Look for signs of automated attacks in a web server access log.
- The app's AI can read findings. Adding a site or starting a scan shows a card first.
