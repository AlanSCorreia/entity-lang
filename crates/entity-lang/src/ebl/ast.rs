//! EBL AST.

use crate::span::Span;

#[derive(Clone, Debug, PartialEq)]
pub struct EblModule {
    pub version: u32,
    pub id: String,
    pub memories: Vec<MemoryBlock>,
    pub senses: Vec<SenseDecl>,
    pub states: Vec<StateDecl>,
    pub handlers: Vec<EventHandler>,
    pub timers: Vec<TimerDecl>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MemoryBlock {
    pub fields: Vec<MemoryField>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MemoryField {
    pub name: String,
    pub ty: TypeRef,
    pub default: Option<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SenseDecl {
    pub name: String,
    pub params: Vec<SenseParam>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SenseParam {
    pub name: String,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: Option<TypeRef>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeRef {
    pub name: String,
    pub optional: bool,
    pub args: Vec<TypeRef>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StateDecl {
    pub name: String,
    pub default: bool,
    pub items: Vec<StateItem>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StateItem {
    OnEnter(Block),
    OnExit(Block),
    When {
        guard: Expr,
        target: Option<String>,
        body: Option<Block>,
        else_item: Option<Box<StateItem>>,
        span: Span,
    },
    Every {
        every: Duration,
        guard: Option<Expr>,
        body: Block,
        span: Span,
    },
    After {
        after: Duration,
        guard: Option<Expr>,
        target: Option<String>,
        body: Option<Block>,
        span: Span,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventHandler {
    pub event: String,
    pub params: Vec<Param>,
    pub guard: Option<Expr>,
    pub priority: Option<Priority>,
    pub phase: Option<Phase>,
    pub result: Option<TypeRef>,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimerDecl {
    pub every: Option<Duration>,
    pub after: Option<Duration>,
    pub guard: Option<Expr>,
    pub target: Option<String>,
    pub body: Option<Block>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Priority {
    High,
    Normal,
    Low,
    Number(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Pre,
    Post,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duration {
    pub value: f32,
    pub unit: DurationUnit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DurationUnit {
    Ticks,
    Seconds,
    Milliseconds,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub statements: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Let {
        name: String,
        value: Expr,
        fallback: Option<Block>,
        span: Span,
    },
    Assign {
        target: Expr,
        value: Expr,
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    If {
        condition: Expr,
        then_block: Block,
        else_block: Option<Block>,
        span: Span,
    },
    For {
        binding: String,
        iterable: Expr,
        body: Block,
        span: Span,
    },
    Transaction {
        guard: Option<Expr>,
        body: Block,
        else_block: Option<Block>,
        span: Span,
    },
    Expr {
        expr: Expr,
        span: Span,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number {
        value: f32,
        unit: Option<String>,
    },
    String(String),
    Bool(bool),
    Ident(String),
    Symbol(SymbolRef),
    Member {
        object: Box<Expr>,
        member: String,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Arg>,
    },
    Unary {
        op: UnaryOp,
        value: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Optional(Box<Expr>),
    Group(Box<Expr>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolRef {
    pub namespace: String,
    pub name: String,
    pub custom: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    pub name: Option<String>,
    pub value: Expr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Not,
    Negate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
}
