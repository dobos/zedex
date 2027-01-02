//! Attributes, such as `[at(0x1601), destroys(AF)]`.
//!
//! The parser takes any name with any values, so it needs no change for a new
//! attribute. What exists is in one table here: the name, what it can stand
//! at, and which values it needs. `check_attributes` compares each attribute
//! with it.
//!
//! An override takes one away with `[!default]`. This is only possible there.
//!
//! Attributes only say how something is translated, never what the program
//! means. Names of registers and sections are only checked for their form;
//! whether they exist is a question for others.

use super::types::{KnownKind, KnownType};
use super::{Checker, Position};
use crate::messages::{MessageKind, Place};
use crate::target::REGISTER_EXAMPLES;
use crate::tree::{
    Attribute, DeclarationKind, Expression, ExpressionKind, Function,
};

/// An owner is what an attribute stands at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Owner {
    Function,
    /// A function with `override`. It can have all that a function can.
    FunctionOverride,
    /// The type of a function pointer.
    FunctionType,
    Parameter,
    /// A variable outside of functions, or a `static` one.
    Variable,
    /// A variable that only exists while its function runs.
    Local,
    Structure,
    Assembly,
    Section,
    /// An `override` with nothing but a name.
    Override,
    /// An `override` of a section.
    SectionOverride,
}

impl Owner {
    /// Describe the owner for a message.
    ///
    /// # Returns
    /// The word with its article.
    fn describe(self) -> &'static str {
        match self {
            Self::Function | Self::FunctionOverride => "a function",
            Self::FunctionType => "the type of a function pointer",
            Self::Parameter => "a parameter",
            Self::Variable => "a global or static variable",
            Self::Local => "a local variable",
            Self::Structure => "a struct",
            Self::Assembly => "an asm block",
            Self::Section => "a section",
            Self::Override => "an override with only a name",
            Self::SectionOverride => "the override of a section",
        }
    }

    /// Check whether the owner changes the attributes of something else.
    ///
    /// # Returns
    /// True if it can take some away.
    fn is_override(self) -> bool {
        matches!(
            self,
            Self::Override | Self::SectionOverride | Self::FunctionOverride
        )
    }

    /// Check whether a rule is for this owner.
    ///
    /// # Arguments
    /// * `rule` - The rule.
    ///
    /// # Returns
    /// True if the attribute can stand here.
    fn is_possible(self, rule: &Rule) -> bool {
        let owner = match self {
            Self::FunctionOverride => Self::Function,
            owner => owner,
        };
        rule.owners.contains(&owner)
    }
}

/// A demand says which values an attribute needs in its brackets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Demand {
    /// None, and no brackets.
    Nothing,
    /// A constant number.
    Address,
    /// A number of bytes.
    Size,
    /// A text that is not empty.
    Text,
    /// The name of a register or section.
    Name,
    /// Names, or nothing and no brackets.
    Names,
    /// Whatever somebody likes.
    Anything,
}

/// A rule describes one attribute.
struct Rule {
    name: &'static str,
    owners: &'static [Owner],
    demand: Demand,
    /// How it is written, for messages.
    example: &'static str,
}

/// The attributes that say where a parameter travels.
pub(crate) const PLACES: [&str; 3] = ["register", "stack", "atreturnaddress"];

/// The attributes that a function with `override` takes over in another way,
/// because their values belong to the file of the other one.
const KEPT: [&str; 2] = ["at", "section"];

/// The attributes that describe the block of a function. So they say nothing
/// about the block of an override.
const DESCRIPTIONS: [&str; 3] = ["destroys", "restores", "careful"];

/// The attribute that does nothing.
const BANANA: &str = "banana";

/// All attributes, in the order of the alphabet.
const RULES: [Rule; 17] = [
    Rule {
        name: "at",
        owners: &[
            Owner::Function,
            Owner::Variable,
            Owner::Section,
            Owner::Override,
            Owner::SectionOverride,
        ],
        demand: Demand::Address,
        example: "[at(0x4000)]",
    },
    Rule {
        name: "atreturnaddress",
        owners: &[Owner::Parameter],
        demand: Demand::Nothing,
        example: "[atreturnaddress]",
    },
    Rule {
        name: BANANA,
        owners: &[
            Owner::Function,
            Owner::FunctionType,
            Owner::Parameter,
            Owner::Variable,
            Owner::Local,
            Owner::Structure,
            Owner::Assembly,
            Owner::Section,
            Owner::Override,
            Owner::SectionOverride,
        ],
        demand: Demand::Anything,
        example: "[banana]",
    },
    Rule {
        name: "careful",
        owners: &[Owner::Function],
        demand: Demand::Nothing,
        example: "[careful]",
    },
    Rule {
        name: "default",
        owners: &[Owner::Section, Owner::SectionOverride],
        demand: Demand::Nothing,
        example: "[default]",
    },
    Rule {
        name: "destroys",
        owners: &[Owner::Function, Owner::FunctionType, Owner::Assembly],
        demand: Demand::Names,
        example: REGISTER_EXAMPLES.destroys,
    },
    Rule {
        name: "file",
        owners: &[Owner::Section, Owner::SectionOverride],
        demand: Demand::Text,
        example: "[file(\"level.bin\")]",
    },
    Rule {
        name: "interrupt",
        owners: &[Owner::Function],
        demand: Demand::Nothing,
        example: "[interrupt]",
    },
    Rule {
        name: "noreturn",
        owners: &[Owner::Function, Owner::FunctionType],
        demand: Demand::Nothing,
        example: "[noreturn]",
    },
    Rule {
        name: "readonly",
        owners: &[Owner::Section, Owner::SectionOverride],
        demand: Demand::Nothing,
        example: "[readonly]",
    },
    Rule {
        name: "register",
        owners: &[Owner::Parameter, Owner::Local],
        demand: Demand::Name,
        example: REGISTER_EXAMPLES.register,
    },
    Rule {
        name: "restores",
        owners: &[Owner::Function, Owner::FunctionType, Owner::Assembly],
        demand: Demand::Names,
        example: REGISTER_EXAMPLES.restores,
    },
    Rule {
        name: "returns",
        owners: &[Owner::Function, Owner::FunctionType],
        demand: Demand::Name,
        example: REGISTER_EXAMPLES.returns,
    },
    Rule {
        name: "section",
        owners: &[Owner::Function, Owner::Variable, Owner::Override],
        demand: Demand::Name,
        example: "[section(SLOW)]",
    },
    Rule {
        name: "size",
        owners: &[Owner::Section, Owner::SectionOverride],
        demand: Demand::Size,
        example: "[size(0x1000)]",
    },
    Rule {
        name: "stack",
        owners: &[Owner::Parameter],
        demand: Demand::Nothing,
        example: "[stack]",
    },
    Rule {
        name: "variables",
        owners: &[Owner::Section, Owner::SectionOverride],
        demand: Demand::Name,
        example: "[variables(RAM)]",
    },
];

impl Checker<'_> {
    /// Check the attributes of everything outside of functions, and those of
    /// parameters.
    pub(super) fn check_all_attributes(&mut self) {
        let program = self.program;
        for (source, file) in program.sources.iter().enumerate() {
            self.position = Position {
                source,
                ..Position::default()
            };
            for declaration in &file.file.declarations {
                match &declaration.kind {
                    DeclarationKind::Function(function) => {
                        let owner = if function.is_override {
                            Owner::FunctionOverride
                        } else {
                            Owner::Function
                        };
                        self.check_function_attributes(function, owner);
                    }
                    DeclarationKind::FunctionType(function) => {
                        let owner = Owner::FunctionType;
                        self.check_function_attributes(function, owner);
                    }
                    DeclarationKind::Variables(variables) => {
                        let count = variables.variables.len();
                        let attributes = &variables.attributes;
                        self.check_attributes(
                            attributes,
                            Owner::Variable,
                            count,
                        );
                    }
                    DeclarationKind::Structure(structure) => {
                        let attributes = &structure.attributes;
                        self.check_attributes(attributes, Owner::Structure, 1);
                    }
                    DeclarationKind::Override(changed) => {
                        let attributes = &changed.attributes;
                        self.check_attributes(attributes, Owner::Override, 1);
                    }
                    DeclarationKind::Section(section) => {
                        let owner = if section.is_override {
                            Owner::SectionOverride
                        } else {
                            Owner::Section
                        };
                        self.check_attributes(&section.attributes, owner, 1);
                    }
                    DeclarationKind::Enumeration(_)
                    | DeclarationKind::Alias(_) => {}
                }
            }
        }
    }

    /// Check the attributes of a function and of its parameters.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `owner` - Whether it is one, or only the type of one.
    fn check_function_attributes(&mut self, function: &Function, owner: Owner) {
        self.check_attributes(&function.attributes, owner, 1);
        for parameter in &function.parameters {
            self.check_attributes(&parameter.attributes, Owner::Parameter, 1);
        }
        self.check_function_registers(function);
        for parameter in &function.parameters {
            self.check_parameter_place(function, parameter);
        }
        if owner != Owner::FunctionType {
            self.check_combinations(function);
        }
        let result = self.resolve_type(&function.result);
        let has_result = result.is_some_and(|r| r.kind != KnownKind::Void);
        let attributes = &function.attributes;
        if let Some(attribute) = find_attribute(attributes, "noreturn")
            && has_result
        {
            let text = format!(
                "{} never comes back, so it can have no result",
                function.name
            );
            self.report(attribute.place, MessageKind::WrongAttribute, text);
        }
        if owner != Owner::FunctionType
            && let Some(attribute) = find_attribute(attributes, "interrupt")
            && (has_result || !function.parameters.is_empty())
        {
            let text = format!(
                "the hardware calls {}, so it can have no parameters and no \
                 result",
                function.name
            );
            self.report(attribute.place, MessageKind::WrongAttribute, text);
        }
    }

    /// Check whether a function, or the type of one, has an attribute.
    ///
    /// # Arguments
    /// * `index` - Its symbol.
    /// * `name` - The attribute.
    ///
    /// # Returns
    /// True if it has.
    pub(super) fn has_attribute(&self, index: usize, name: &str) -> bool {
        let function = self.get_function(index);
        function.is_some_and(|function| {
            find_attribute(&function.attributes, name).is_some()
        })
    }

    /// Check whether a function is `naked`.
    ///
    /// # Arguments
    /// * `index` - Its symbol.
    ///
    /// # Returns
    /// True if it has nothing but `asm` blocks.
    pub(super) fn is_naked(&self, index: usize) -> bool {
        self.get_function(index).is_some_and(|found| found.is_naked)
    }

    /// Check the attributes of one declaration or `asm` block.
    ///
    /// # Arguments
    /// * `attributes` - The attributes.
    /// * `owner` - What they stand at.
    /// * `count` - How many names are declared together.
    pub(super) fn check_attributes(
        &mut self,
        attributes: &[Attribute],
        owner: Owner,
        count: usize,
    ) {
        for (index, attribute) in attributes.iter().enumerate() {
            let name = &attribute.name;
            let Some(rule) = RULES.iter().find(|rule| rule.name == name) else {
                self.report_unknown_attribute(attribute);
                continue;
            };
            if name == BANANA {
                let text = "time flies like an arrow, fruit flies like a \
                            banana; this one does nothing else";
                let kind = MessageKind::Banana;
                self.report(attribute.place, kind, text.to_string());
                continue;
            }
            if !owner.is_possible(rule) {
                let owners = rule.owners.iter().filter(|o| !o.is_override());
                let owners = owners.map(|owner| owner.describe());
                let owners = owners.collect::<Vec<_>>().join(" or ");
                let text = format!(
                    "{name} belongs to {owners}, not to {}",
                    owner.describe()
                );
                let kind = MessageKind::MisplacedAttribute;
                self.report(attribute.place, kind, text);
                continue;
            }
            if attributes[..index].iter().any(|other| other.name == *name) {
                let text = format!("{name} is here already");
                let kind = MessageKind::RepeatedAttribute;
                self.report(attribute.place, kind, text);
                continue;
            }
            if attribute.is_removed {
                self.check_removed_attribute(attribute, owner);
                continue;
            }
            self.check_attribute_values(attribute, rule, owner);
            let is_single =
                rule.demand == Demand::Address || rule.name == "register";
            if is_single && count > 1 {
                let text = format!(
                    "these are {count} variables, but only one can be there; \
                     declare each of them alone"
                );
                let kind = MessageKind::WrongAttribute;
                self.report(attribute.place, kind, text);
            }
        }
    }

    /// Check an attribute with `!`. Whether there is one to take away is a
    /// question for the override.
    ///
    /// # Arguments
    /// * `attribute` - The attribute.
    /// * `owner` - What it stands at.
    fn check_removed_attribute(&mut self, attribute: &Attribute, owner: Owner) {
        let name = &attribute.name;
        let text = if !owner.is_override() {
            format!(
                "[!{name}] takes {name} away from something that is declared \
                 somewhere else, so it needs override; here, leave it out"
            )
        } else if DESCRIPTIONS.contains(&name.as_str()) {
            format!(
                "{name} describes the other function, and an override does \
                 not keep it, so there is nothing to take away"
            )
        } else if !attribute.values.is_empty() {
            format!("to take {name} away, write only [!{name}]")
        } else {
            return;
        };
        self.report(attribute.place, MessageKind::WrongAttribute, text);
    }

    /// Check what stands in the brackets of an attribute.
    ///
    /// # Arguments
    /// * `attribute` - The attribute.
    /// * `rule` - What it needs.
    /// * `owner` - What it stands at. The numbers of a section are checked
    ///   with the section.
    fn check_attribute_values(
        &mut self,
        attribute: &Attribute,
        rule: &Rule,
        owner: Owner,
    ) {
        let values = &attribute.values;
        let has_names = values.iter().all(is_name);
        let (is_right, needed) = match rule.demand {
            Demand::Nothing => (values.is_empty(), "no values"),
            Demand::Address => (values.len() == 1, "one address"),
            Demand::Size => (values.len() == 1, "one number"),
            Demand::Text => (find_text(attribute).is_some(), "one text"),
            Demand::Name => (values.len() == 1 && has_names, "one name"),
            Demand::Names => (has_names, "names"),
            Demand::Anything => (true, ""),
        };
        if !is_right {
            let text =
                format!("{} needs {needed}, as in {}", rule.name, rule.example);
            let kind = MessageKind::WrongAttribute;
            self.report(attribute.place, kind, text);
            return;
        }
        let is_section =
            matches!(owner, Owner::Section | Owner::SectionOverride);
        if rule.demand == Demand::Address && !is_section {
            self.calculate_for(&values[0], &KnownType::new(KnownKind::U16));
        }
    }

    /// Report an attribute that does not exist.
    ///
    /// # Arguments
    /// * `attribute` - The attribute.
    fn report_unknown_attribute(&mut self, attribute: &Attribute) {
        // The banana is for those who find it.
        let names = RULES.iter().map(|rule| rule.name);
        let names = names.filter(|name| *name != BANANA);
        let text = format!(
            "there is no attribute {}; possible are {}",
            attribute.name,
            names.collect::<Vec<_>>().join(", ")
        );
        self.report(attribute.place, MessageKind::UnknownAttribute, text);
    }
}

/// Find an attribute.
///
/// # Arguments
/// * `attributes` - All attributes of something.
/// * `name` - Its name.
///
/// # Returns
/// The first one with this name that is not taken away, or nothing.
pub(super) fn find_attribute<'a>(
    attributes: &'a [Attribute],
    name: &str,
) -> Option<&'a Attribute> {
    let mut attributes = attributes.iter();
    attributes.find(|found| found.name == name && !found.is_removed)
}

/// Find an attribute that is taken away.
///
/// # Arguments
/// * `attributes` - All attributes of an override.
/// * `name` - Its name.
///
/// # Returns
/// The first one with this name and a `!`, or nothing.
pub(super) fn find_removed_attribute<'a>(
    attributes: &'a [Attribute],
    name: &str,
) -> Option<&'a Attribute> {
    let mut attributes = attributes.iter();
    attributes.find(|found| found.name == name && found.is_removed)
}

/// Check whether a function with `override` gets a copy of an attribute of the
/// other one.
///
/// # Arguments
/// * `name` - The name of the attribute.
///
/// # Returns
/// True for all that a function can have, except for those that describe the
/// other block, and for `at` and `section`.
pub(crate) fn is_inherited(name: &str) -> bool {
    let mut rules = RULES.iter();
    rules
        .any(|rule| rule.name == name && rule.owners.contains(&Owner::Function))
        && !KEPT.contains(&name)
        && !DESCRIPTIONS.contains(&name)
        && name != BANANA
}

/// Check whether a section can have an attribute.
///
/// # Arguments
/// * `name` - The name of the attribute.
///
/// # Returns
/// True if there is such an attribute, and it can stand at a section.
pub(super) fn is_section_attribute(name: &str) -> bool {
    let mut rules = RULES.iter();
    rules.any(|rule| rule.name == name && rule.owners.contains(&Owner::Section))
}

/// Find the name in the brackets of an attribute.
///
/// # Arguments
/// * `attribute` - The attribute.
///
/// # Returns
/// The name and its place. Nothing after a mistake.
pub(super) fn find_name(attribute: &Attribute) -> Option<(&str, Place)> {
    let value = attribute.values.first()?;
    match &value.kind {
        ExpressionKind::Name(name) => Some((name, value.place)),
        _ => None,
    }
}

/// Find the text in the brackets of an attribute.
///
/// # Arguments
/// * `attribute` - The attribute.
///
/// # Returns
/// The text. Nothing if it is empty or something else is there.
pub(super) fn find_text(attribute: &Attribute) -> Option<String> {
    let [value] = &attribute.values[..] else {
        return None;
    };
    match &value.kind {
        ExpressionKind::StringConstant(text) if !text.is_empty() => {
            Some(String::from_utf8_lossy(text).into())
        }
        _ => None,
    }
}

/// Check whether an expression is only a name.
///
/// # Arguments
/// * `value` - The expression.
///
/// # Returns
/// True for `HL`, false for `HL + 1` or `5`.
fn is_name(value: &Expression) -> bool {
    matches!(value.kind, ExpressionKind::Name(_))
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_attributes.rs"]
mod tests;
