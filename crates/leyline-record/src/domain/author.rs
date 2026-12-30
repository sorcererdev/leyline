//! Who came to a step.

use crate::domain::ids::{AuthorId, Fields};

/// A person as git names one in a commit: a name and an email address, trimmed, and with
/// what is not UTF-8 replaced. A save names the person whose commits the folder would
/// make, so that a person's saves and commits are by one author on each of their machines.
///
/// Never a fixed word such as "me": two people would be one author for good.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Person {
    pub name: String,
    pub email: String,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Author {
    Person(Person),
    /// A program that changes code for a person.
    Agent {
        /// The program's name.
        name: String,
        /// The name of its session, which must last beyond the machine: the program's own
        /// id of the conversation, not a number counted here. Empty when not known.
        session: String,
        worked_for: Person,
    },
    /// Nobody known: the change was found on the disk.
    Unknown,
}

impl Author {
    /// BLAKE3 of which of the three it is and its strings, in the order written above. A
    /// note holds this id only, so the words can be erased without touching a note.
    pub fn id(&self) -> AuthorId {
        let fields = Fields::of("author");
        let fields = match self {
            Author::Person(person) => person.fed_to(fields.fixed(&[1])),
            Author::Agent {
                name,
                session,
                worked_for,
            } => worked_for.fed_to(fields.fixed(&[2]).string(name).string(session)),
            Author::Unknown => fields.fixed(&[3]),
        };
        AuthorId(fields.id())
    }
}

impl Person {
    fn fed_to(&self, fields: Fields) -> Fields {
        fields.string(&self.name).string(&self.email)
    }
}
