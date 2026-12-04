# Requirements: Writing Stats

## Purpose
A writer sees how much and when they write: words, pages and time per day, week, month and year, with streaks, peaks and goals. The log uses Final Draft's `productivity.db` format so existing history can be brought in and a copy taken out. It never touches a screenplay.

## Requirements

### Recording
- **REQ-STATS-001:** A writing session opens on the first edit, is extended by each further edit, and closes when no edit arrives within the timeout. Its end is the last edit plus the timeout.
- **REQ-STATS-002:** A session also closes at each top-of-hour, when the document is replaced, and when the app closes; its end never passes the current time.
- **REQ-STATS-003:** Saving, changing document settings and moving the caret are not edits. No session is recorded without an edit.
- **REQ-STATS-004:** A session records words added and deleted and pages added and deleted as separate gross totals. Words are counted in the Script body only; pages are fractional.
- **REQ-STATS-005:** The timeout is 3, 5, 10, 15, 30 or 60 minutes, default 3, chosen in the Writing Stats window and kept in global settings.
- **REQ-STATS-006:** Recording never delays typing and does nothing while the writer is idle. A crash loses at most 15 seconds of the open session.
- **REQ-STATS-007:** Each Sprint Timer run is recorded with its start, end, goal seconds (none for a stopwatch) and active seconds excluding pauses.
- **REQ-STATS-008:** Each app launch and exit is recorded.

### Window
- **REQ-STATS-009:** Tools → Writing Stats and the toolbar Stats item open the window; a second activation brings it forward. Writing continues in the main window while it is open, and it updates as sessions are recorded.
- **REQ-STATS-010:** The window follows the app appearance.
- **REQ-STATS-011:** Cards show current streak, longest streak, peak weekdays and peak hours. A streak day has words or pages added; a streak still counts when today is empty and yesterday was not.
- **REQ-STATS-012:** The writer picks Words, Pages or Time and Day, Week, Month or Year, and steps to earlier or later periods. The chart shows one bar per hour, day or month with the period total and date.
- **REQ-STATS-013:** Hours and days are those of the place where the writing was recorded. Weeks start on Sunday.
- **REQ-STATS-014:** A heat map of 53 weeks shades each day by the selected metric, outlines the shown period, and jumps to a clicked day.
- **REQ-STATS-015:** The Ridge chart stacks the focus day (by hour) or hour (by minute) in front of the periods before it; scrolling or the arrow keys move the focus.

### Goals
- **REQ-STATS-016:** Set Goals holds one optional goal per metric and per day, week, month and year. Time goals are in minutes.
- **REQ-STATS-017:** The period total shows progress against the matching goal; Week and Month charts draw the daily goal, Year the monthly goal.

### Import and export
- **REQ-STATS-018:** Import merges a chosen Final Draft `productivity.db` into the log. Rows already present and sessions without edits are skipped. The chosen file is only read.
- **REQ-STATS-019:** Export writes a complete copy of the log in the same format.

## Non-goals
- Per-document statistics, timezone re-projection, editing recorded sessions.
- A promise that Final Draft accepts an exported file.

## Constraints
- The log is one file per user, shared by every open document.
- A log whose format version is not 2 is left untouched and recording is off for that run.

Blueprint: [features/writing-stats.md](../../blueprints/features/writing-stats.md)
