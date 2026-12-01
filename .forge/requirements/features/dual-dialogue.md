# Requirements: Dual Dialogue

## Purpose
Writers edit a supported two-sided dialogue passage as a bounded group while keeping ordinary screenplay paragraphs, safe editing, predictable pagination, and correct print output. Alt Dialogue on dual members is owned by [alt-dialogue.md](alt-dialogue.md).

## Requirements

### Group shape and toggle
- **REQ-DUAL-001:** A dual-dialogue group is a grouping over ordered screenplay paragraphs: exactly two Character-capability cues in order, each followed by zero or more Dialogue- or Parenthetical-capability paragraphs. Either side may be empty, which differs from a missing paragraph.
- **REQ-DUAL-002:** Recognition uses the exact Character, Dialogue, and Parenthetical capabilities of the current element definitions. Arbitrary or case-variant labels never act as members.
- **REQ-DUAL-003:** The system enables a group when the Body caret is collapsed on an ungrouped Character paragraph, which becomes the left cue. The next Character after the optional left run is the right cue. A further Character starts another candidate and does not invalidate this one.
- **REQ-DUAL-004:** A candidate is rejected only when its members actually overlap an existing group. Adjacent groups stay distinct and no placeholder paragraph is added.
- **REQ-DUAL-005:** Toggle disables the existing group when the caret is collapsed on any member.
  - *Accept:* Given a noncollapsed selection, a Title Page position, a non-Character position, a missing right cue, wrong member types, or overlap, when toggling, then nothing changes, including history.
- **REQ-DUAL-006:** Format offers Dual Dialogue for an eligible group and Undual Dialogue for an existing group, for Body content only. Command+D on macOS and Control+Alt+D on Windows toggle it. Invalid state, wrong surface, or wrong modifiers change nothing. Edit has no dual item.

### Editing
- **REQ-DUAL-007:** Enable and disable preserve member order, identities, text, runs, and direct formatting.
- **REQ-DUAL-008:** Text, paste, run-style, and alignment edits keep the group. A structure-breaking edit removes the affected grouping and applies the ordinary edit as one reversible operation. Failed edits change nothing.
- **REQ-DUAL-009:** Removing a side's last Dialogue or Parenthetical leaves that side empty and grouped. Removing the last right Dialogue keeps both Character cues.
- **REQ-DUAL-010:** Enter at the end of the final right Dialogue creates the paragraph chosen by that member's Return rule, outside the group. An unresolved target is a consumed no-op.
- **REQ-DUAL-011:** A Type change that invalidates the member pattern keeps the group's members and only deactivates two-column presentation. Explicit disable is the only operation that unwraps a group.
- **REQ-DUAL-012:** Apply Template maps unmatched members to the target's Action type without unwrapping, reordering, or changing the group's text, runs, identities, or overrides. If no active projection remains, members lay out sequentially once each. Undo and redo derive active or inactive state from the restored definitions.
- **REQ-DUAL-013:** The Elements inspector reports definition values only. It never edits group members or infers membership.

### Editor navigation
- **REQ-DUAL-014:** At most one Body group is active for ordinary sequential editing. Clicking in an inactive column selects that position and activates the group on the next layout. Focus follows selection even when noncollapsed.
- **REQ-DUAL-015:** Moving down into a group selects the first Character at its start; moving up into it selects the end of the final right member. Left and Right across a boundary use the matching edge.
- **REQ-DUAL-016:** Leaving by pointer, navigation, an outside caret, focus loss, modal or surface change, document replacement, or group removal clears active presentation without unwrapping. Changing modes resets preferred vertical position.
- **REQ-DUAL-017:** Dotted boundaries appear only around the active Body group, stay clipped, and follow the theme.

### Layout and pagination
- **REQ-DUAL-018:** A group with an active projection uses two synchronized equal-width columns with a fixed gap, sized from the General definition's extent and overrides. Character cues center in their columns.
- **REQ-DUAL-019:** A group without an active projection lays out each member once in ordinary sequential flow, with no two-column geometry.
- **REQ-DUAL-020:** Column height and page fit use per-line leading from the styles actually on each visual line. Placement advances by the taller side. Fit uses the lower side's final bottom against the bottom margin.
- **REQ-DUAL-021:** Spacing before a group combines with adjacent spacing by maximum, not sum, with the usual top-of-page rules.
- **REQ-DUAL-022:** A group that fits the remaining page stays whole; otherwise it moves to a fresh page when it fits there. Members make no separate keep-with-next decisions.
- **REQ-DUAL-023:** Only a group too large for an empty page spills or splits, always making forward progress without blank-page loops. No MORE/CONT'D text is generated. See [page-layout.md](page-layout.md).

### FDX preservation
- **REQ-DUAL-024:** The system saves and reloads supported dual source with its wrapper, ordered members, content, identities, direct overrides, attachments, and opaque descendants. Member Types are bounded nonempty exact labels, including arbitrary and case-distinct ones.
- **REQ-DUAL-025:** Only the current two-cue member pattern derives active sides. Other supported member patterns stay valid inactive source without an invented right cue. Type changes never unwrap or discard members.
- **REQ-DUAL-026:** Unsupported wrapper structure stays opaque and fabricates no group. Unsafe or ambiguous member association fails with a bounded error. Unwrapping removes only data owned by the group, and undo restores it.
- **REQ-DUAL-027:** Repeated foreign paragraph IDs on supported members are retained unchanged with distinct session identities. A repeated ID alone never selects an owner, and unsafe wrapper identities or unrelated conflicts are still rejected.
- **REQ-DUAL-028:** Opaque children and unknown attributes, including Bookmark, stay bound to their exact member or wrapper and never alter membership, text, layout, or output. Bookmark behavior is unsupported.
- **REQ-DUAL-029:** Split keeps owner-bound source on the left member only. Join keeps the survivor's source. Deletion removes the owner's source. Wrapper source is removed with the wrapper and never moved to members. Undo and redo restore exact snapshots.
- **REQ-DUAL-030:** Alternate-dialogue entries stay with their surviving owner through edits and Type changes and remain after owner deletion as orphans. Their behavior is defined in [alt-dialogue.md](alt-dialogue.md).
- **REQ-DUAL-031:** Save and reopen preserve valid group content and source relationships. Unsafe or unsupported structures are never silently rewritten.
- **REQ-DUAL-032:** Print and export never expose alternate copies or orphans. Print composition is owned by [exports-and-print.md](exports-and-print.md).

## Non-goals
- A closed element-type vocabulary for members.
- Groups of more than two cues or nested groups.

Blueprint: [features/dual-dialogue.md](../../blueprints/features/dual-dialogue.md)
