; Leyline's own. Node kinds are those of tree-sitter-json 0.24.8.
;
; A part of a JSON file: a key of the top-level object, with its value, named by the
; key without its quotes (name_trim), escapes as written. An empty key names nothing.
(document
  (object
    (pair key: (string) @name (#not-eq? @name "\"\"")) @definition.key))
