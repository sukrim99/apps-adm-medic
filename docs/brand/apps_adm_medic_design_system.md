---
name: "apps-adm-medic — Clinical Operations Design System"
description: "Modern, high-contrast, ultra-lightweight clinical administration design system for independent general practitioner clinics."
---

## Overview

`apps-adm-medic` is designed for non-technical clinic staff (Admin, Resepsionis, Asisten, Dokter) operating rapidly in front of patients on older PCs, laptops, or tablets over a local clinic LAN.

The visual direction is **Modern Clinical Minimalism**: generous whitespace, crisp `1px` structural borders, `8px` rounded corners, zero backdrop-blur or heavy animations, and high-contrast WCAG AA typography. Every screen uses everyday Indonesian clinical terminology ("Daftar Pasien", "Cek Tensi & Vital", "Periksa Dokter", "Serahkan Obat", "Bayar & Cetak Struk") and highlights one unmistakable primary action per workflow stage.

## Colors

The palette pairs **Clinical Teal** (`#0F766E`) for primary actions and active navigation with cool slate neutrals (`#F6F8FA` page ground, `#FFFFFF` card surface, `#0F172A` primary ink) for effortless scanning under bright clinic lighting. Semantic status colors are reserved strictly for clinical and operational states (waiting, warning, success, drug allergy/error).

```yaml
colors:
  info: "#1D4ED8"
  on-info: "#FFFFFF"
  info-soft: "#DBEAFE"
  on-info-soft: "#1E3A8A"
  warning: "#B45309"
  on-warning: "#FFFFFF"
  warning-soft: "#FEF3C7"
  on-warning-soft: "#78350F"
  success: "#15803D"
  on-success: "#FFFFFF"
  success-soft: "#DCFCE7"
  on-success-soft: "#14532D"
  danger: "#B91C1C"
  on-danger: "#FFFFFF"
  danger-soft: "#FEE2E2"
  on-danger-soft: "#7F1D1D"
  light:
    primary: "#0F766E"
    on-primary: "#FFFFFF"
    primary-hover: "#115E59"
    primary-container: "#CCFBF1"
    on-primary-container: "#003733"
    secondary: "#466460"
    on-secondary: "#FFFFFF"
    secondary-container: "#C5E6E1"
    on-secondary-container: "#173532"
    background: "#F6F8FA"
    on-background: "#0F172A"
    surface: "#FFFFFF"
    on-surface: "#0F172A"
    surface-subtle: "#EEF2F6"
    on-surface-subtle: "#475569"
    surface-variant: "#E2E8F0"
    on-surface-variant: "#334155"
    outline: "#64748B"
    outline-variant: "#CBD5E1"
  dark:
    primary: "#80D5CB"
    on-primary: "#003733"
    primary-hover: "#64BAB0"
    primary-container: "#0F766E"
    on-primary-container: "#CCFBF1"
    secondary: "#ACCDC8"
    on-secondary: "#173532"
    secondary-container: "#304E4B"
    on-secondary-container: "#C5E6E1"
    background: "#0B1420"
    on-background: "#F1F5F9"
    surface: "#111C2D"
    on-surface: "#F1F5F9"
    surface-subtle: "#1A273B"
    on-surface-subtle: "#94A3B8"
    surface-variant: "#24344D"
    on-surface-variant: "#CBD5E1"
    outline: "#64748B"
    outline-variant: "#334155"
```

## Typography

Typography prioritizes instant legibility on standard clinic monitors and tablets. **Wix Madefor Display** gives page titles and KPI figures crisp geometric structure, **Radio Canada Big** keeps patient names, SOAP notes, and table rows comfortable to read at `16px` baseline, and **Spline Sans Mono** renders medical record numbers (`RM-000001`), queue codes (`A-001`), and Rupiah totals with `tabular-nums` alignment.

```yaml
typography:
  display-lg:
    fontFamily: "Wix Madefor Display"
    fontSize: 36px
    fontWeight: 700
    lineHeight: 44px
    letterSpacing: -0.5px
  display-lg-mobile:
    fontFamily: "Wix Madefor Display"
    fontSize: 28px
    fontWeight: 700
    lineHeight: 36px
    letterSpacing: -0.25px
  headline-lg:
    fontFamily: "Wix Madefor Display"
    fontSize: 24px
    fontWeight: 700
    lineHeight: 32px
    letterSpacing: -0.25px
  headline-md:
    fontFamily: "Wix Madefor Display"
    fontSize: 20px
    fontWeight: 600
    lineHeight: 28px
    letterSpacing: -0.15px
  title-md:
    fontFamily: "Wix Madefor Display"
    fontSize: 16px
    fontWeight: 600
    lineHeight: 24px
    letterSpacing: 0px
  body-lg:
    fontFamily: "Radio Canada Big"
    fontSize: 16px
    fontWeight: 400
    lineHeight: 24px
    letterSpacing: 0px
  body-md:
    fontFamily: "Radio Canada Big"
    fontSize: 14px
    fontWeight: 400
    lineHeight: 20px
    letterSpacing: 0px
  label-lg:
    fontFamily: "Radio Canada Big"
    fontSize: 14px
    fontWeight: 600
    lineHeight: 20px
    letterSpacing: 0.1px
  label-sm:
    fontFamily: "Radio Canada Big"
    fontSize: 12px
    fontWeight: 600
    lineHeight: 16px
    letterSpacing: 0.2px
  mono-md:
    fontFamily: "Spline Sans Mono"
    fontSize: 14px
    fontWeight: 500
    lineHeight: 20px
    letterSpacing: 0px
  mono-sm:
    fontFamily: "Spline Sans Mono"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 16px
    letterSpacing: 0px
```

## Layout & Spacing

The application shell uses a persistent `220px` left sidebar (collapsible below `960px`) paired with a `56px` compact top bar and a fluid main workspace (`max-w-7xl`). A strict `4px`/`8px` spacing scale keeps metric cards, queue tables, and clinical forms aligned without crowding. Primary touch and click targets maintain at least `44px` height.

```yaml
spacing:
  gutter-xs: 4px
  gutter-sm: 8px
  gutter-md: 16px
  gutter-lg: 24px
  gutter-xl: 32px
  section: 32px
  page-margin: 24px
```

## Elevation & Depth

Hierarchy relies on **tonal surface contrast and crisp `1px` borders** (`outline-variant`) rather than drop shadows or frosted-glass blurs. Cards sit on `#FFFFFF` (`surface`) over `#F6F8FA` (`background`) with `1px` borders; nested panels and table headers use `#EEF2F6` (`surface-subtle`). Modals and dropdowns use a subtle, single-layer border with minimal shadow so rendering stays instant on 2 GB RAM devices.

## Shapes

Clean, approachable clinical geometry with consistent `8px` corners for cards, inputs, and primary buttons, `6px` for compact badges and table controls, and `9999px` pills for status tags and role indicators.

```yaml
rounded:
  sm: 6px
  DEFAULT: 8px
  md: 8px
  lg: 12px
  full: 9999px
```

## Motion & Micro-interaction

Motion is minimal and strictly functional so older clinic hardware never stutters. Hover and focus transitions on buttons, sidebar links, and table rows complete in `100ms` using color/opacity only. No looping animations, no layout-shifting transitions, and full respect for `prefers-reduced-motion`.

```yaml
motion:
  state-change:
    duration: 100ms
    delay: 0ms
    timingFunction: ease-out
  surface-enter:
    duration: 180ms
    delay: 0ms
    timingFunction: cubic-bezier(0.2, 0, 0, 1)
```

## Voice & Content Strategy

- **Tone:** Direct, calm, and everyday Indonesian clinical language. Avoid technical engineering or English hospital jargon (*triage*, *dispense*, *commit*); use **Daftar Pasien**, **Cek Tensi & Vital**, **Periksa Dokter**, **Serahkan Obat**, and **Bayar & Cetak Struk**.
- **Capitalisation:** Title Case for navigation items, page headings, and primary buttons; Sentence case for helper text, alerts, and table empty states.
- **Numbers & Dates:** Indonesian locale formatting (`Rp 45.000`, `22 Des 2026`, `08:45 WIB`) with `tabular-nums` on all queue numbers (`A-001`), RM numbers (`RM-000142`), and currency columns.
- **Empty & Error States:** State clearly what is missing and provide the single next action (e.g., *"Belum ada pasien dalam antrean hari ini. Daftarkan kunjungan baru untuk memulai."*).

## Components

Component implementations live as individual HTML sticker sheet files in
`components/`. Each file contains the canonical, styled HTML components with
`<!-- COMPONENT: name -->` comment markers. Read each file before use.

- **Badge** → `@components/badge.html` — `badge-numeric`, `badge-dot`
- **Button** → `@components/button.html` — `button-primary`, `button-icon`, `button-with-icon`
- **Card** → `@components/card.html` — `card-elevated`, `card-action`, `card-interactive`, `card-interactive-2`
- **Table** → `@components/table.html` — `table-standard`, `table-interactive`, `table-selectable`
- **Typography** → `@components/typography.html` — `typography-display`, `typography-body`, `typography-label`
