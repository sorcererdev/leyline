; Montjoie's own; tree-sitter-rust's tags.scm is not used. Node kinds are those of
; tree-sitter-rust 0.24.2.
;
; Free functions, methods and a trait's method signatures are one kind.
(function_item name: (identifier) @name) @definition.function
(function_signature_item name: (identifier) @name) @definition.function
(struct_item name: (type_identifier) @name) @definition.struct
(enum_item name: (type_identifier) @name) @definition.enum
(union_item name: (type_identifier) @name) @definition.union
(trait_item name: (type_identifier) @name) @definition.trait
; a type alias, and an associated type in a trait (declared) or an impl (defined)
(type_item name: (type_identifier) @name) @definition.type
(associated_type name: (type_identifier) @name) @definition.type
(const_item name: (identifier) @name) @definition.constant
(static_item name: (identifier) @name) @definition.static
(macro_definition name: (identifier) @name) @definition.macro
; an inline module; `mod foo;` has no body and is no definition. Product code compares
; the kind `module` as a string (`changed` marks it "(module)", `dupes` leaves it out of
; its sets of exact copies, as it does a file's module), so do not rename this capture
; casually.
(mod_item name: (identifier) @name body: (declaration_list)) @definition.module
; An impl block is named by its header: `impl`, then the trait and `for` if any, then
; the type, each as written, with single spaces between. Its generic parameter list,
; a leading `unsafe` and its `where` clause are not in the name. `@name` is the `impl`
; keyword alone, so the trait, type, bounds and `where` clause are ordinary nodes and
; in its hash anyway; keep_name only writes the keyword as itself, not as `$self`. A
; negative implementation's `!` is a part of its own.
(impl_item !trait "impl" @name type: (_) @unit.name) @definition.impl
(impl_item "impl" @name "!"? @unit.name trait: (_) @unit.name "for" @unit.name type: (_) @unit.name) @definition.impl
