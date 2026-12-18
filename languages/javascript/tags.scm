; Leyline's own; tree-sitter-javascript's tags.scm is not used (it tags references and
; signatures for code navigation, not the definitions an address needs). Node kinds are
; those of tree-sitter-javascript 0.25.0, JSX included. The patterns follow
; languages/typescript/tags.scm, less what only TypeScript has.
;
; When two patterns capture one node, the first in this file is the definition.

(function_declaration name: (identifier) @name) @definition.function
(generator_function_declaration name: (identifier) @name) @definition.function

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

; CommonJS: `module.exports = function handler() {}`, or a named class, is that
; function or class.
(expression_statement
  (assignment_expression
    left: (member_expression
      object: (identifier) @_module
      property: (property_identifier) @_exports)
    right: [(function_expression name: (identifier) @name) (generator_function name: (identifier) @name)])
  (#eq? @_module "module")
  (#eq? @_exports "exports")) @definition.function
(expression_statement
  (assignment_expression
    left: (member_expression
      object: (identifier) @_module
      property: (property_identifier) @_exports)
    right: (class name: (identifier) @name))
  (#eq? @_module "module")
  (#eq? @_exports "exports")) @definition.class

; The default export, when it is not a named declaration (see TypeScript's tags.scm).
(export_statement
  "default" @name
  value: [(function_expression !name) (generator_function !name) (arrow_function)]) @definition.function
(export_statement
  value: [(function_expression name: (identifier) @name) (generator_function name: (identifier) @name)]) @definition.function
(export_statement "default" @name value: (class !name)) @definition.class
(export_statement value: (class name: (identifier) @name)) @definition.class
(export_statement "default" @name value: (object)) @definition.object

; Classes and their members: a method, a getter and a setter are methods; a field is a
; property declared in the class body.
(class_declaration name: (identifier) @name) @definition.class
(method_definition name: (_) @name) @definition.method
(field_definition property: (_) @name) @definition.field
