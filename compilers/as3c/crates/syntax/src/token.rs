//! Token classes, in the order of ASC's `Tokens.java`.

macro_rules! tokens {
    ($($v:ident = $name:literal),* $(,)?) => {
        /// A token class. The order and names follow ASC's `Tokens.tokenClassNames`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum T { $($v),* }

        impl T {
            /// ASC's `Token.getTokenClassName`, used in error messages.
            pub fn class_name(self) -> &'static str {
                match self { $(T::$v => $name),* }
            }
        }
    };
}

tokens! {
    Eos = "end of program",
    Minus = "minus",
    MinusMinus = "minusminus",
    Not = "not",
    NotEquals = "notequals",
    StrictNotEquals = "strictnotequals",
    Modulus = "modulus",
    ModulusAssign = "modulusassign",
    BitwiseAnd = "bitwiseand",
    LogicalAnd = "logicaland",
    LogicalAndAssign = "logicalandassign",
    BitwiseAndAssign = "bitwiseandassign",
    LeftParen = "leftparen",
    RightParen = "rightparen",
    Mult = "mult",
    MultAssign = "multassign",
    Comma = "comma",
    Dot = "dot",
    DoubleDot = "doubledot",
    TripleDot = "tripledot",
    DotLessThan = "dotlessthan",
    Div = "div",
    DivAssign = "divassign",
    Colon = "colon",
    DoubleColon = "doublecolon",
    Semicolon = "semicolon",
    QuestionMark = "questionmark",
    AtSign = "atsign",
    LeftBracket = "leftbracket",
    RightBracket = "rightbracket",
    BitwiseXor = "bitwisexor",
    LogicalXor = "logicalxor",
    LogicalXorAssign = "logicalxorassign",
    BitwiseXorAssign = "bitwisexorassign",
    LeftBrace = "leftbrace",
    BitwiseOr = "bitwiseor",
    LogicalOr = "logicalor",
    LogicalOrAssign = "logicalorassign",
    BitwiseOrAssign = "bitwiseorassign",
    RightBrace = "rightbrace",
    BitwiseNot = "bitwisenot",
    Plus = "plus",
    PlusPlus = "plusplus",
    PlusAssign = "plusassign",
    LessThan = "lessthan",
    LeftShift = "leftshift",
    LeftShiftAssign = "leftshiftassign",
    LessThanOrEquals = "lessthanorequals",
    Assign = "assign",
    MinusAssign = "minusassign",
    Equals = "equals",
    StrictEquals = "strictequals",
    GreaterThan = "greaterthan",
    GreaterThanOrEquals = "greaterthanorequals",
    RightShift = "rightshift",
    RightShiftAssign = "rightshiftassign",
    UnsignedRightShift = "unsignedrightshift",
    UnsignedRightShiftAssign = "unsignedrightshiftassign",
    Abstract = "abstract",
    As = "as",
    Break = "break",
    Case = "case",
    Catch = "catch",
    Class = "class",
    Const = "const",
    Continue = "continue",
    Debugger = "debugger",
    Default = "default",
    Delete = "delete",
    Do = "do",
    Else = "else",
    Enum = "enum",
    Extends = "extends",
    False = "false",
    Final = "final",
    Finally = "finally",
    For = "for",
    Function = "function",
    Get = "get",
    Goto = "goto",
    If = "if",
    Implements = "implements",
    Import = "import",
    In = "in",
    Include = "include",
    Instanceof = "instanceof",
    Interface = "interface",
    Is = "is",
    Namespace = "namespace",
    Config = "config",
    Native = "native",
    New = "new",
    Null = "null",
    Package = "package",
    Private = "private",
    Protected = "protected",
    Public = "public",
    Return = "return",
    Set = "set",
    Static = "static",
    Super = "super",
    Switch = "switch",
    Synchronized = "synchronized",
    This = "this",
    Throw = "throw",
    Throws = "throws",
    Transient = "transient",
    True = "true",
    Try = "try",
    Typeof = "typeof",
    Use = "use",
    Var = "var",
    Void = "void",
    Volatile = "volatile",
    While = "while",
    With = "with",
    Identifier = "identifier",
    NumberLiteral = "numberliteral",
    RegexpLiteral = "regexpliteral",
    StringLiteral = "stringliteral",
    NegMinLongLiteral = "negminlongliteral",
    XmlLiteral = "xmlliteral",
    XmlPart = "xmlpart",
    XmlMarkup = "xmlmarkup",
    XmlText = "xmltext",
    XmlTagEndEnd = "xmltagendend",
    XmlTagStartEnd = "xmltagstartend",
    AttributeIdentifier = "attributeidentifier",
    DocComment = "docComment",
    BlockComment = "blockComment",
    SlashSlashComment = "slashslashcomment",
    Eol = "end of line",
    Empty = "<empty>",
    Error = "<error>",
}

impl T {
    /// Reserved words recognized by the scanner (ASC's `Scanner.reservedWord`).
    pub fn reserved(word: &[u16]) -> Option<T> {
        if word.len() < 2 || word.len() > 10 || word.iter().any(|&c| !(b'a' as u16..=b'z' as u16).contains(&c)) {
            return None;
        }
        let w: String = word.iter().map(|&c| c as u8 as char).collect();
        Some(match w.as_str() {
            "as" => T::As,
            "break" => T::Break,
            "case" => T::Case,
            "catch" => T::Catch,
            "class" => T::Class,
            "const" => T::Const,
            "continue" => T::Continue,
            "default" => T::Default,
            "delete" => T::Delete,
            "do" => T::Do,
            "else" => T::Else,
            "extends" => T::Extends,
            "false" => T::False,
            "finally" => T::Finally,
            "for" => T::For,
            "function" => T::Function,
            "get" => T::Get,
            "if" => T::If,
            "implements" => T::Implements,
            "import" => T::Import,
            "in" => T::In,
            "include" => T::Include,
            "instanceof" => T::Instanceof,
            "interface" => T::Interface,
            "is" => T::Is,
            "namespace" => T::Namespace,
            "new" => T::New,
            "null" => T::Null,
            "package" => T::Package,
            "private" => T::Private,
            "protected" => T::Protected,
            "public" => T::Public,
            "return" => T::Return,
            "set" => T::Set,
            "super" => T::Super,
            "switch" => T::Switch,
            "this" => T::This,
            "throw" => T::Throw,
            "true" => T::True,
            "try" => T::Try,
            "typeof" => T::Typeof,
            "use" => T::Use,
            "var" => T::Var,
            "void" => T::Void,
            "while" => T::While,
            "with" => T::With,
            _ => return None,
        })
    }

    /// ASC's `XMLTokenSet`: tokens that can be an XML name (identifiers and all keywords).
    pub fn in_xml_set(self) -> bool {
        matches!(self, T::Identifier) || (self as u32 >= T::Abstract as u32 && self as u32 <= T::With as u32)
    }

    /// ASC's `StatementTokenSet`.
    pub fn in_statement_set(self) -> bool {
        matches!(
            self,
            T::Super
                | T::LeftBrace
                | T::If
                | T::Switch
                | T::Do
                | T::While
                | T::For
                | T::With
                | T::Continue
                | T::Break
                | T::Return
                | T::Throw
                | T::Try
                | T::LeftBracket
                | T::DocComment
        )
    }

    /// ASC's `binary_precedence` table (0 = not a binary operator).
    pub fn binary_precedence(self) -> u8 {
        match self {
            T::Comma => 1,
            T::Assign
            | T::BitwiseAndAssign
            | T::BitwiseOrAssign
            | T::BitwiseXorAssign
            | T::DivAssign
            | T::LeftShiftAssign
            | T::LogicalAndAssign
            | T::LogicalOrAssign
            | T::LogicalXorAssign
            | T::MinusAssign
            | T::MultAssign
            | T::ModulusAssign
            | T::PlusAssign
            | T::RightShiftAssign
            | T::UnsignedRightShiftAssign => 2,
            T::QuestionMark => 3,
            T::LogicalOr => 4,
            T::LogicalAnd => 5,
            T::BitwiseOr => 6,
            T::BitwiseXor => 7,
            T::BitwiseAnd => 8,
            T::Equals | T::NotEquals | T::StrictEquals | T::StrictNotEquals => 9,
            T::GreaterThan | T::GreaterThanOrEquals | T::LessThan | T::LessThanOrEquals | T::Instanceof | T::Is | T::As | T::In => 10,
            T::LeftShift | T::RightShift | T::UnsignedRightShift => 11,
            T::Minus | T::Plus => 12,
            T::Div | T::Modulus | T::Mult => 13,
            _ => 0,
        }
    }
}
