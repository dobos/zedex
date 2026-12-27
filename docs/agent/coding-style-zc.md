# Coding style: ZC

Written together with the owner; only what was agreed so far.

- Attributes are always on a line of their own, above what they belong to, also for parameters:

      // Print 0 to 9999.
      [[at(0x1A1B), changes(AF, BC)]]
      extern void print_number(
          [[register(BC)]]
          u16 number
      );
