# Product

## Register

**Product** — app UI (a Windows desktop utility with a single window and a system-tray
icon). Design serves the workflow; it is never the show.

## Users & Purpose

- One developer on Windows, managing their local dev environment: Windows services and
  XAMPP, ports and processes, projects and profiles, winget packages, Docker, WSL, local
  databases — and machine health via **Nexus Doctor** (system probes, the Claude chat
  Archiver, VS Code cleanup, disk hygiene).
- Context: the app lives in the system tray all day. It gets opened for seconds — check,
  act, dismiss. Zero patience for friction, zero tolerance for jank.
- Primary jobs: start/stop a service, kill a port, run a health scan, archive/restore
  Claude chats, reclaim disk space, launch a project — each in as few clicks as the
  action honestly needs.

## Brand personality

**Native. Honest. Invisible.** It should feel like a first-party desktop utility that
happens to know about services, containers and AI agents — never like a web app in a
window. The visual language is inherited from the upstream macOS app (system font stack,
master-detail layouts, restrained controls) with Windows font and control fallbacks; the
goal is "at home on the host OS", not a literal clone of any one OS.

Honesty is product DNA: every Doctor finding carries an honest `[Speed]` / `[Storage]` /
`[Info]` tag, missing tools are named instead of faked, and the app never claims disk
cleanup makes a machine faster (it doesn't).

## Design principles

1. **Native-feeling first.** System font stack (`Inter` with `Segoe UI Variable`/`Segoe UI`
   fallbacks), master-detail layouts, familiar switches/segmented controls/round selection
   checkboxes, 8px rhythm, sentence case, restrained accent (≤ ~10% of any screen).
2. **Dark mode is flat** — 1px borders + tonal surfaces, no shadows. Light mode gently lifted.
3. **One accent** (theme tokens); status always = semantic color **plus** label/icon, never
   color alone.
4. **Read-only by default.** Every mutation is explicit, confirmable, and journaled — the UI
   must make destructive vs. safe actions visually unmistakable (danger styling + two-step
   confirms for anything permanent). Confirmation gates live in Rust, not the frontend.
5. **No layout jank.** Skeletons over spinners, fixed-height headers whose contents may swap,
   every long list scrolls inside its own card.
6. **Platform honesty.** A capability that does not exist on this platform returns a typed
   error and a page that says so; it never shows mock data or an empty success state.

## Anti-references

- The Electron look: custom web chrome, marketing-style UI inside an app window, cards nested
  in cards.
- Dashboard slop: hero metrics, gradient text, side-stripe accent borders, uppercase eyebrow
  labels over every section.
- CleanMyMac-style alarmism: no scare badges, no fake "boost" buttons, no red for things that
  are merely informational.

## Accessibility

WCAG 2.1 AA contrast; visible `:focus-visible` rings everywhere; custom-looking controls keep
real native inputs underneath (sr-only pattern); every animation has a
`prefers-reduced-motion` alternative.
