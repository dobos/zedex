# Coding style: ZC

Written together with the owner; only what was agreed so far.

- Attributes are always on a line of their own, above what they belong to, also for parameters:

      // Print 0 to 9999.
      [at(0x1A1B), destroys(AF, BC)]
      extern void print_small_u16(
          [register(BC)]
          u16 number
      );
- The same for sections:

      [at(0x8000), size(0x7F58), default]
      section PROGRAM;
- Names of types have small letters, as in C: `struct point`, `typedef f5 float;` (D311).
  - A variable cannot have the name of a type. If both want the same one, the type gets a longer name: `ball_state ball;`.
  - The type of a function pointer ends in `_callback`: `function void key_callback(u8 key);`.
- Names of functions begin with a verb and say with which type they work, in the words of the language: `print_char`, `find_str_end`, `print_u16`.
  This and `ptr`, as in `get_str_ptr`, are the only exceptions from the rule against abbreviations (D312).
- American spelling, also in comments: `color`, not `colour` (D314).
- Constants are in capitals. If a name is as general as `ADD` or `END`, it gets a word in front: `F5_ADD`.
