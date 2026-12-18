; Leyline's own. Node kinds are those of tree-sitter-md 0.5.4, its block grammar
; (LANGUAGE), whose `section` is a heading and everything up to the next heading of the
; same or a higher level, holding the sections below it.
;
; When two patterns capture one node, the first in this file is the definition.

; A section with an ATX heading (`## Refund window`) is named by the heading's text.
(section (atx_heading heading_content: (inline) @name)) @definition.section

; A heading with no text (`#` alone) names its section by its marker: `#`, `##`, ...
(section (atx_heading . (_) @name)) @definition.section
