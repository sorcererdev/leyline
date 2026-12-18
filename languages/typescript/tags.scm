; Leyline's own; tree-sitter-typescript's tags.scm is not used (it tags references and
; signatures for code navigation, not the definitions an address needs). Node kinds are
; those of tree-sitter-typescript 0.23.2, the same in its TypeScript and TSX grammars.
; Used by the languages `typescript` and `tsx`.
;
; When two patterns capture one node, the first in this file is the definition.

; Functions: a declaration, a generator, and an overload signature (one definition with
; the implementation below it: merge_adjacent).
(function_declaration name: (identifier) @name) @definition.function
(generator_function_declaration name: (identifier) @name) @definition.function
(function_signature name: (identifier) @name) @definition.function

; A `const`, `let` or `var` bound to a function or an arrow is a function (before the
; variable patterns below, which capture the same node). A declaration of several
; names is one definition, named by the first function among them.
(lexical_declaration
  (variable_declarator
    name: (identifier) @name
    value: [(arrow_function) (function_expression) (generator_function)])) @definition.function
(variable_declaration
  (variable_declarator
    name: (identifier) @name
    value: [(arrow_function) (function_expression) (generator_function)])) @definition.function

; Any other `const`, `let` or `var` with a plain name, named by its first: a
; destructuring pattern names nothing.
(lexical_declaration (variable_declarator name: (identifier) @name)) @definition.variable
(variable_declaration (variable_declarator name: (identifier) @name)) @definition.variable

; The default export, when it is not a named declaration (`export default function
; Page`, caught above through widening): an anonymous function, arrow or class is named
; `default` after its keyword, a named function or class expression by its name, and an
; object literal is `default`, a container of its methods.
(export_statement
  "default" @name
  value: [(function_expression !name) (generator_function !name) (arrow_function)]) @definition.function
(export_statement
  value: [(function_expression name: (identifier) @name) (generator_function name: (identifier) @name)]) @definition.function
(export_statement "default" @name value: (class !name)) @definition.class
(export_statement value: (class name: (type_identifier) @name)) @definition.class
(export_statement "default" @name value: (object)) @definition.object

; Classes and their members. A field is a property declared in the class body; a
; method, a getter, a setter, an overload signature and an abstract method are methods.
(class_declaration name: (type_identifier) @name) @definition.class
(abstract_class_declaration name: (type_identifier) @name) @definition.class
(method_definition name: (_) @name) @definition.method
(method_signature name: (_) @name) @definition.method
(abstract_method_signature name: (_) @name) @definition.method
(public_field_definition name: (_) @name) @definition.field

; Types.
(interface_declaration name: (type_identifier) @name) @definition.interface
(type_alias_declaration name: (type_identifier) @name) @definition.type
(enum_declaration name: (identifier) @name) @definition.enum

; Namespaces: `namespace A.B {}`, `module M {}`, and `declare module "x" {}`, named
; without its quotes (name_trim).
(internal_module name: (_) @name) @definition.namespace
(module name: (_) @name) @definition.namespace
