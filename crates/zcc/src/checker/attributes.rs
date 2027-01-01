//! Attributes, such as `[at(0x1601), changes(AF)]`.
//!
//! The parser takes any name with any values, so it needs no change for a new
//! attribute. What exists is in one table here: the name, what it can stand
//! at, and which values it needs. `check_attributes` compares each attribute
//! with it.
//!
//! Attributes only say how something is translated, never what the program
//! means. Names of registers and sections are only checked for their form;
//! whether they exist is a question for others.

use super::types::{KnownKind, KnownType};
use super::{Checker, Position};
use crate::messages::MessageKind;
use crate::tree::{
    Attribute, DeclarationKind, Expression, ExpressionKind, Function,
};

/// An owner is what an attribute stands at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Owner {
    Function,
    /// The type of a function pointer.
    FunctionType,
    Parameter,
    /// A variable outside of functions, or a `static` one.
    Variable,
    /// A variable that only exists while its function runs.
    Local,
    Structure,
    Assembly,
    /// An `override` with nothing but the name of a function.
    Adjustment,
}

impl Owner {
    /// Describe the owner for a message.
    ///
    /// # Returns
    /// The word with its article.
    fn describe(self) -> &'static str {
        match self {
            Self::Function => "a function",
            Self::FunctionType => "the type of a function pointer",
            Self::Parameter => "a parameter",
            Self::Variable => "a global or static variable",
            Self::Local => "a local variable",
            Self::Structure => "a struct",
            Self::Assembly => "an asm block",
            Self::Adjustment => "an override with only a name",
        }
    }
}

/// A demand says which values an attribute needs in its brackets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Demand {
    /// None, and no brackets.
    Nothing,
    /// A constant number.
    Address,
    /// The name of a register or section.
    Name,
    /// At least one name.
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

/// The attribute that does nothing.
const BANANA: &str = "banana";

/// All attributes, in the order of the alphabet.
const RULES: [Rule; 12] = [
    Rule {
        name: "at",
        owners: &[Owner::Function, Owner::Variable],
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
            Owner::Adjustment,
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
        name: "changes",
        owners: &[Owner::Function, Owner::FunctionType, Owner::Assembly],
        demand: Demand::Names,
        example: "[changes(AF, BC)]",
    },
    Rule {
        name: "interrupt",
        owners: &[Owner::Function],
        demand: Demand::Nothing,
        example: "[interrupt]",
    },
    Rule {
        name: "naked",
        owners: &[Owner::Function],
        demand: Demand::Nothing,
        example: "[naked]",
    },
    Rule {
        name: "noreturn",
        owners: &[Owner::Function, Owner::FunctionType],
        demand: Demand::Nothing,
        example: "[noreturn]",
    },
    Rule {
        name: "register",
        owners: &[Owner::Parameter, Owner::Local],
        demand: Demand::Name,
        example: "[register(HL)]",
    },
    Rule {
        name: "returns",
        owners: &[Owner::Function, Owner::FunctionType],
        demand: Demand::Name,
        example: "[returns(DE)]",
    },
    Rule {
        name: "section",
        owners: &[Owner::Function, Owner::Variable, Owner::Adjustment],
        demand: Demand::Name,
        example: "[section(SLOW)]",
    },
    Rule {
        name: "stack",
        owners: &[Owner::Parameter],
        demand: Demand::Nothing,
        example: "[stack]",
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
                        let owner = Owner::Function;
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
                    DeclarationKind::Adjustment(adjustment) => {
                        let attributes = &adjustment.attributes;
                        self.check_attributes(attributes, Owner::Adjustment, 1);
                    }
                    DeclarationKind::Enumeration(_)
                    | DeclarationKind::Alias(_)
                    | DeclarationKind::Section(_) => {}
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
        if owner == Owner::Function {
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
        if owner == Owner::Function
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
            if !rule.owners.contains(&owner) {
                let owners = rule.owners.iter().map(|owner| owner.describe());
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
            self.check_attribute_values(attribute, rule);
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

    /// Check what stands in the brackets of an attribute.
    ///
    /// # Arguments
    /// * `attribute` - The attribute.
    /// * `rule` - What it needs.
    fn check_attribute_values(&mut self, attribute: &Attribute, rule: &Rule) {
        let values = &attribute.values;
        let has_names = values.iter().all(is_name);
        let (is_right, needed) = match rule.demand {
            Demand::Nothing => (values.is_empty(), "no values"),
            Demand::Address => (values.len() == 1, "one address"),
            Demand::Name => (values.len() == 1 && has_names, "one name"),
            Demand::Names => (!values.is_empty() && has_names, "names"),
            Demand::Anything => (true, ""),
        };
        if !is_right {
            let text =
                format!("{} needs {needed}, as in {}", rule.name, rule.example);
            let kind = MessageKind::WrongAttribute;
            self.report(attribute.place, kind, text);
            return;
        }
        if rule.demand == Demand::Address {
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
/// The first one with this name, or nothing.
pub(super) fn find_attribute<'a>(
    attributes: &'a [Attribute],
    name: &str,
) -> Option<&'a Attribute> {
    attributes.iter().find(|attribute| attribute.name == name)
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
