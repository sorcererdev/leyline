; Leyline's own. Node kinds are those of tree-sitter-toml-ng 0.7.0.
;
; A part of a TOML file: a key at the top (before the first table header), named by
; its key as written (`a.b = 1` is `a.b`), and a table, named by its header's key
; (`[server.limits]` is `server.limits`). An array of tables, `[[x]]`, is one table
; per element: `x`, `x#2`, ...
(document (pair [(bare_key) (quoted_key) (dotted_key)] @name) @definition.key)
(table [(bare_key) (quoted_key) (dotted_key)] @name) @definition.table
(table_array_element [(bare_key) (quoted_key) (dotted_key)] @name) @definition.table
