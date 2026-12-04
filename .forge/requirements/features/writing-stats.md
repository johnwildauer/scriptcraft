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
- **REQ-STATS-012:** The writer picks Words, Pages or Time and Hour, Day, Week, Month or Year. Left and Right step to the earlier or later period; Up and Down move one range out or in; each exists as a button and as an arrow key. The chart shows one bar per minute, hour, day or month with the period total and date.
- **REQ-STATS-013:** Hours and days are those of the place where the writing was recorded. Weeks start on Sunday.
- **REQ-STATS-014:** A heat map of 53 weeks shades each day by the selected metric, outlines the shown period, and jumps to a clicked day.
- **REQ-STATS-015:** The Ridge chart draws the shown period in front of the periods before it, at every range. The number of periods drawn, including the shown one, is 4, 8, 12, 16, 24 or 36, default 12, chosen in the window and kept in global settings. Range, arrows, total and heat-map outline behave as in the bar chart; scrolling over either chart steps the period.
- **REQ-STATS-020:** The value scale of both charts is fixed for a metric and range at the largest bar anywhere in the log, so heights stay comparable while stepping through history.

### Goals
- **REQ-STATS-016:** Writing Goals holds one optional goal each for pages, words and time. Each has a value and a Day, Week, Month or Year frequency; time is entered in minutes or hours. Goals are stored one row per metric, as Final Draft stores them.
- **REQ-STATS-017:** When the shown range matches a goal's frequency the period total shows progress against it; otherwise it states the goal. Week and Month charts draw a daily goal, Year a monthly goal.

### Import
- **REQ-STATS-018:** File → Import Writing Stats from Final Draft finds Final Draft's stats file, asks for confirmation and merges it into the log, then shows the result in the Writing Stats window. A file picker appears when no file is found. Rows already present and sessions without edits are skipped; goals are taken only when the log has none. The source file is only read.
- **REQ-STATS-019:** The log file is itself a Final Draft stats file; there is no export action.

## Non-goals
- Per-document statistics, timezone re-projection, editing recorded sessions.
- A promise that Final Draft accepts the log file.

## Constraints
- The log is one file per user, shared by every open document.
- A log whose format version is not 2 is left untouched and recording is off for that run.

Blueprint: [features/writing-stats.md](../../blueprints/features/writing-stats.md)
