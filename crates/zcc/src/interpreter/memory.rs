//! The memory of the interpreter.
//!
//! A byte only exists here if something was stored in it (D219). So reading
//! one that was never written is noticed, and no size has to be chosen. Only
//! how many addresses there are comes from the target.
//!
//! Each variable gets the first free addresses, as low as possible. One byte
//! stays free between two of them, and nobody gets the address 0. So reading
//! behind the end of an array is noticed, too. A program cannot rely on these
//! addresses: in the real one, all is at another place. Only what has `[at]`
//! is where the source says.
//!
//! Memory is used for global and `static` variables all the time, and for
//! those of a function while it runs. Afterwards their bytes are gone.

use std::collections::{BTreeMap, BTreeSet};

use crate::intermediate::{
    ADDRESS_TYPE, Data, DataKind, DataPart, NumberType, StringOperation,
    count_units,
};
use crate::lowering::Translation;
use crate::target::{
    CALLBACK_HEAD_SIZE, CALLBACK_SIZE, MEMORY_SIZE, combine_bytes, split_number,
};

/// How many bytes a function gets. They are never written, only the address
/// counts.
const FUNCTION_SIZE: i64 = 1;

/// The lowest address that a variable can get.
const FIRST_ADDRESS: i64 = 1;

/// The name of a second buffer for messages. The library of the program has
/// nothing to do with it here.
const SECOND_BUFFER: &str = "a second buffer";

/// A memory has all bytes that were stored.
pub struct Memory {
    /// The bytes by their addresses.
    bytes: BTreeMap<i64, u8>,
    /// What has a place.
    ranges: Vec<Range>,
    /// What went wrong for data without a place.
    missing: BTreeMap<String, String>,
    /// The addresses of functions, with their names.
    functions: BTreeMap<i64, String>,
    /// The callbacks by their addresses.
    callbacks: BTreeMap<i64, Callback>,
    /// How many bytes the variables of the whole program have.
    variables: i64,
    /// How many bytes constants and strings have.
    constants: i64,
    /// How many bytes all functions have that run at the moment.
    local: i64,
    /// The most that they had.
    largest_local: i64,
}

/// A callback is code that goes on to a function with one more value.
#[derive(Clone)]
pub struct Callback {
    /// The name of the function.
    pub name: String,
    /// What it gets in front of the arguments of the caller.
    pub value: i64,
}

/// A range is the place of a variable.
struct Range {
    name: String,
    start: i64,
    size: i64,
    is_local: bool,
}

impl Memory {
    /// Build the memory as it is before the program starts.
    ///
    /// # Arguments
    /// * `program` - The program with its data.
    ///
    /// # Returns
    /// The memory with the start values, and 0 for variables without one.
    /// What has no place is only noted, it matters if a function uses it.
    pub fn new(program: &Translation) -> Self {
        let data = &program.data;
        let mut memory = Self {
            bytes: BTreeMap::new(),
            ranges: vec![],
            missing: BTreeMap::new(),
            functions: BTreeMap::new(),
            callbacks: BTreeMap::new(),
            variables: 0,
            constants: 0,
            local: 0,
            largest_local: 0,
        };
        for gap in data.iter().filter_map(|data| data.as_ref().err()) {
            memory.missing.insert(gap.name.clone(), gap.to_string());
        }
        let data: Vec<&Data> = data.iter().flatten().collect();
        // Fixed addresses come first, so that the others stay away from them.
        for data in &data {
            if let Some(start) = data.location.get_address() {
                memory.add_range(&data.name, start, data.size, false);
            }
        }
        let placed = memory.place_blocks(program, &data);
        for data in &data {
            match data.kind {
                DataKind::Variable => memory.variables += data.size,
                DataKind::Constant => memory.constants += data.size,
                DataKind::External => {}
            }
            if data.location.get_address().is_some()
                || placed.contains(&*data.name)
            {
                continue;
            }
            if data.kind == DataKind::External {
                let text = format!(
                    "{} is extern without [at], so nobody knows its address",
                    data.name
                );
                memory.missing.insert(data.name.clone(), text);
            } else if let Err(text) =
                memory.place_item(&data.name, data.size, false)
            {
                memory.missing.insert(data.name.clone(), text);
            }
        }
        for name in list_function_names(program) {
            if let Ok(start) = memory.place_item(&name, FUNCTION_SIZE, false) {
                memory.functions.insert(start, name);
            }
        }
        // A start value can have the address of any other data.
        for data in &data {
            if let Err(text) = memory.store_data(data) {
                memory.missing.insert(data.name.clone(), text);
            }
        }
        memory
    }

    /// Place the variables that are set at once. They have to be directly
    /// behind each other, without a free byte.
    ///
    /// # Arguments
    /// * `program` - The program.
    /// * `data` - Its data.
    ///
    /// # Returns
    /// The names of those that have a place now.
    fn place_blocks<'a>(
        &mut self,
        program: &'a Translation,
        data: &[&Data],
    ) -> BTreeSet<&'a str> {
        let mut placed = BTreeSet::new();
        for block in &program.memory_blocks {
            let variables = block.variables.iter().filter_map(|name| {
                let found = data.iter().find(|data| data.name == *name)?;
                let is_free = found.location.get_address().is_none();
                is_free.then_some((name, found.size))
            });
            let Ok(mut start) = self.find_space(&block.section, block.size)
            else {
                continue;
            };
            for (name, size) in variables {
                self.add_range(name, start, size, false);
                start += size;
                placed.insert(&**name);
            }
        }
        placed
    }

    /// Store the start value of data.
    ///
    /// # Arguments
    /// * `data` - The data.
    ///
    /// # Errors
    /// Fails if it has the address of something without a place.
    fn store_data(&mut self, data: &Data) -> Result<(), String> {
        // Without a start value, a variable is 0 (D222).
        let zeros = [DataPart::Zeros(data.size)];
        let parts = match &data.parts {
            Some(parts) => &parts[..],
            None if data.kind == DataKind::External => return Ok(()),
            None => &zeros,
        };
        let mut address = self.find_address(&data.name)?;
        for part in parts {
            let bytes = match part {
                // Nobody reads the code, so it is not there.
                DataPart::Callback(name) => {
                    let start = address;
                    address += CALLBACK_HEAD_SIZE;
                    self.add_callback(start, name, address);
                    continue;
                }
                DataPart::Jump(function, name, distance) => {
                    let value = self.find_address(name)? + distance;
                    self.add_callback(address, function, value);
                    address += CALLBACK_SIZE;
                    continue;
                }
                DataPart::Number(kind, value) => {
                    split_number(*value, kind.get_size())
                }
                DataPart::String(characters) => characters.clone(),
                DataPart::Address(name, distance) => {
                    let value = self.find_address(name)? + distance;
                    split_number(value, ADDRESS_TYPE.get_size())
                }
                DataPart::Zeros(count) => vec![0; *count as usize],
            };
            self.write_bytes(address, &bytes);
            address += bytes.len() as i64;
        }
        Ok(())
    }

    /// Add a callback.
    ///
    /// # Arguments
    /// * `address` - Where its code is.
    /// * `name` - The function that it goes on to.
    /// * `value` - What this function gets first.
    pub fn add_callback(&mut self, address: i64, name: &str, value: i64) {
        let name = name.to_string();
        self.callbacks.insert(address, Callback { name, value });
    }

    /// Find a callback.
    ///
    /// # Arguments
    /// * `address` - What is called.
    ///
    /// # Returns
    /// The callback, or nothing if there is none.
    pub fn find_callback(&self, address: i64) -> Option<&Callback> {
        self.callbacks.get(&address)
    }

    /// Find the function at an address.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// Its name.
    ///
    /// # Errors
    /// Fails if no function begins there.
    pub fn find_function(&self, address: i64) -> Result<String, String> {
        let found = self.functions.get(&address).cloned();
        found.ok_or_else(|| match address {
            0 => "this calls the address 0".to_string(),
            _ => {
                let place = self.describe_address(address);
                format!("there is no function {place}")
            }
        })
    }

    /// Find the address of data or of a function.
    ///
    /// # Arguments
    /// * `name` - Their name.
    ///
    /// # Returns
    /// The address.
    ///
    /// # Errors
    /// Fails if they have no place.
    pub fn find_address(&self, name: &str) -> Result<i64, String> {
        if let Some(text) = self.missing.get(name) {
            return Err(text.clone());
        }
        let mut ranges = self.ranges.iter();
        let found = ranges.find(|r| !r.is_local && r.name == name);
        found
            .map(|range| range.start)
            .ok_or_else(|| format!("{name} has no address"))
    }

    /// Give something free addresses.
    ///
    /// # Arguments
    /// * `name` - What it is.
    /// * `size` - How many bytes it needs.
    /// * `is_local` - Whether it is gone when the function ends.
    ///
    /// # Returns
    /// The first address.
    ///
    /// # Errors
    /// Fails if there are not enough.
    pub fn place_item(
        &mut self,
        name: &str,
        size: i64,
        is_local: bool,
    ) -> Result<i64, String> {
        let start = self.find_space(name, size)?;
        self.add_range(name, start, size, is_local);
        if is_local {
            self.local += size;
            self.largest_local = self.largest_local.max(self.local);
        }
        Ok(start)
    }

    /// Find free addresses.
    ///
    /// # Arguments
    /// * `name` - For what they are.
    /// * `size` - How many it needs.
    ///
    /// # Returns
    /// The first address. There is a free one on both sides.
    ///
    /// # Errors
    /// Fails if there are not enough.
    fn find_space(&self, name: &str, size: i64) -> Result<i64, String> {
        // The ranges are in the order of their addresses.
        let mut start = FIRST_ADDRESS;
        for range in &self.ranges {
            if start + size < range.start {
                break;
            }
            start = start.max(range.start + range.size + 1);
        }
        if start + size > MEMORY_SIZE {
            return Err(format!("there is no memory left for {name}"));
        }
        Ok(start)
    }

    /// Add a range at its place in the order of addresses.
    ///
    /// # Arguments
    /// * `name` - What is there.
    /// * `start` - Its first address.
    /// * `size` - How many bytes it has.
    /// * `is_local` - Whether it is gone when the function ends.
    fn add_range(&mut self, name: &str, start: i64, size: i64, is_local: bool) {
        let index = self.ranges.partition_point(|r| r.start <= start);
        let name = name.to_string();
        let range = Range {
            name,
            start,
            size,
            is_local,
        };
        self.ranges.insert(index, range);
    }

    /// Remove something that belongs to a function that has ended.
    ///
    /// # Arguments
    /// * `start` - Its first address.
    pub fn remove_item(&mut self, start: i64) {
        let mut ranges = self.ranges.iter();
        let Some(index) = ranges.position(|r| r.is_local && r.start == start)
        else {
            return;
        };
        let range = self.ranges.remove(index);
        for address in range.start..range.start + range.size {
            self.bytes.remove(&address);
            self.callbacks.remove(&address);
        }
        self.local -= range.size;
    }

    /// Load a value.
    ///
    /// # Arguments
    /// * `kind` - Its type.
    /// * `address` - Where it is.
    ///
    /// # Returns
    /// The value.
    ///
    /// # Errors
    /// Fails if one of its bytes was never written.
    pub fn load(&self, kind: NumberType, address: i64) -> Result<i64, String> {
        let mut bytes = Vec::new();
        for index in 0..kind.get_size() {
            let address = ADDRESS_TYPE.convert_value(address + index);
            let Some(byte) = self.bytes.get(&address) else {
                let place = self.describe_address(address);
                return Err(format!("nothing was stored {place} yet"));
            };
            bytes.push(*byte);
        }
        Ok(kind.convert_value(combine_bytes(&bytes)))
    }

    /// Store a value.
    ///
    /// # Arguments
    /// * `kind` - Its type.
    /// * `address` - Where to store it.
    /// * `value` - The value.
    pub fn store(&mut self, kind: NumberType, address: i64, value: i64) {
        self.write_bytes(address, &split_number(value, kind.get_size()));
    }

    /// Copy bytes. Those without a value have none afterwards either.
    ///
    /// # Arguments
    /// * `size` - How many there are.
    /// * `target` - Where the first one goes.
    /// * `source` - Where it is.
    pub fn copy_bytes(&mut self, size: i64, target: i64, source: i64) {
        let get_address =
            |start: i64, index| ADDRESS_TYPE.convert_value(start + index);
        let bytes: Vec<Option<u8>> = (0..size)
            .map(|index| self.bytes.get(&get_address(source, index)).copied())
            .collect();
        for (index, byte) in (0..).zip(bytes) {
            let address = get_address(target, index);
            match byte {
                Some(byte) => self.bytes.insert(address, byte),
                None => self.bytes.remove(&address),
            };
        }
    }

    /// Set bytes to 0.
    ///
    /// # Arguments
    /// * `size` - How many there are.
    /// * `address` - Where the first one is.
    pub fn write_zeros(&mut self, size: i64, address: i64) {
        self.write_bytes(address, &vec![0; size as usize]);
    }

    /// Do something with a string.
    ///
    /// # Arguments
    /// * `operation` - What to do.
    /// * `values` - Its values.
    ///
    /// # Returns
    /// Its results.
    ///
    /// # Errors
    /// Fails if a byte is read that was never written, or if there is no memory
    /// left.
    pub fn execute_string(
        &mut self,
        operation: StringOperation,
        values: &[i64],
    ) -> Result<Vec<i64>, String> {
        match operation {
            StringOperation::Reserve => {
                let start = self.place_item(SECOND_BUFFER, values[0], true)?;
                return Ok(vec![start]);
            }
            StringOperation::Release => {
                self.remove_item(values[0]);
                return Ok(vec![]);
            }
            StringOperation::AlignRight | StringOperation::AlignLeft => {
                return self.shift_string(values);
            }
            _ => {}
        }
        let kind = NumberType::U8;
        let mut position = values[0];
        let mut other = *values.last().expect("each one has values");
        if operation == StringOperation::Compare {
            loop {
                let first = self.load(kind, position)?;
                if first != self.load(kind, other)? {
                    return Ok(vec![0]);
                }
                if first == 0 {
                    return Ok(vec![1]);
                }
                position += 1;
                other += 1;
            }
        }
        let mut left = values[1];
        let start = (position, left);
        while left > 1 {
            let character = match operation {
                StringOperation::FindEnd => self.load(kind, position)?,
                StringOperation::Append | StringOperation::AppendOrStars => {
                    self.load(kind, other)?
                }
                _ => other,
            };
            if character == 0 && operation != StringOperation::AppendCharacter {
                break;
            }
            if operation != StringOperation::FindEnd {
                self.store(kind, position, character);
            }
            position += 1;
            left -= 1;
            if operation == StringOperation::AppendCharacter {
                break;
            }
            other += 1;
        }
        if operation == StringOperation::AppendOrStars
            && self.load(kind, other)? != 0
        {
            (position, left) = start;
            while left > 1 {
                self.store(kind, position, i64::from(b'*'));
                position += 1;
                left -= 1;
            }
        }
        if operation != StringOperation::FindEnd {
            self.store(kind, position, 0);
        }
        Ok(vec![ADDRESS_TYPE.convert_value(position), left])
    }

    /// Fill the place of a string with spaces.
    ///
    /// # Arguments
    /// * `values` - Where its 0 is, and how many bytes are left from there. If
    ///   it goes to the right, also how many characters there are in the end.
    ///
    /// # Returns
    /// Where its 0 is then, and that 1 byte is left.
    ///
    /// # Errors
    /// Fails if a byte of the string was never written.
    fn shift_string(&mut self, values: &[i64]) -> Result<Vec<i64>, String> {
        let kind = NumberType::U8;
        let spaces = values[1] - 1;
        let end = values[0] + spaces;
        let mut characters = vec![i64::from(b' '); spaces as usize];
        let mut start = values[0];
        if let Some(width) = values.get(2) {
            start = end - width;
            for position in start..values[0] {
                characters.push(self.load(kind, position)?);
            }
        }
        for (position, character) in (start..).zip(characters) {
            self.store(kind, position, character);
        }
        self.store(kind, end, 0);
        Ok(vec![ADDRESS_TYPE.convert_value(end), 1])
    }

    /// Write bytes. Behind the last address, the first one follows.
    ///
    /// # Arguments
    /// * `address` - Where the first one goes.
    /// * `bytes` - The bytes.
    fn write_bytes(&mut self, address: i64, bytes: &[u8]) {
        for (address, byte) in (address..).zip(bytes) {
            let address = ADDRESS_TYPE.convert_value(address);
            self.bytes.insert(address, *byte);
        }
    }

    /// Describe an address with the name of what is there.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// The text, such as `at table + 5`, or the number if nothing is there.
    fn describe_address(&self, address: i64) -> String {
        let mut ranges = self.ranges.iter();
        let found = ranges
            .find(|r| (r.start..r.start + r.size).contains(&address))
            .map(|range| (&range.name, address - range.start));
        match found {
            Some((name, 0)) => format!("at {name}"),
            Some((name, distance)) => format!("at {name} + {distance}"),
            None => format!("at the address {address}"),
        }
    }

    /// Describe how much memory was used.
    ///
    /// # Returns
    /// One line for each kind of use, none if there was no use. Variables that
    /// are not in memory do not count.
    pub fn describe_use(&self) -> String {
        let variables = self.variables + self.largest_local;
        let mut text = String::new();
        for (name, size) in [
            ("variables", variables),
            ("constants and strings", self.constants),
        ] {
            if size > 0 {
                let size = count_units(size, "byte");
                text += &format!("memory used for {name}: {size}\n");
            }
        }
        text
    }
}

/// List all functions whose address something can need.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// The names of those with code, and of all that are only used by their
/// address, because they are `extern`. No name is there twice.
fn list_function_names(program: &Translation) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for function in &program.functions {
        names.insert(match function {
            Ok(function) => function.name.clone(),
            Err(gap) => gap.name.clone(),
        });
    }
    let functions = program.functions.iter().flatten();
    let items = functions.flat_map(|function| &function.items);
    let items = items.filter(|item| !item.is_local);
    names.extend(items.map(|item| item.name.clone()));
    let parts = program
        .data
        .iter()
        .flatten()
        .filter_map(|d| d.parts.as_ref());
    names.extend(parts.flatten().filter_map(|part| match part {
        DataPart::Address(name, _) => Some(name.clone()),
        _ => None,
    }));
    // The others are data.
    for data in &program.data {
        names.remove(match data {
            Ok(data) => &data.name,
            Err(gap) => &gap.name,
        });
    }
    names
}

#[cfg(test)]
#[path = "../../tests/unit/interpreter/test_memory.rs"]
mod tests;
