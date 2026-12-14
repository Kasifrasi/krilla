//! Typed helpers for named fields and form calculations.

use super::{JavaScriptAction, OperandKind};
use crate::error::{KrillaError, KrillaResult};
use crate::form::{format::literal, FieldTarget};

impl OperandKind {
    pub(super) fn check(self, target: FieldTarget) -> KrillaResult<()> {
        use KrillaError::InvalidScriptArgument as Invalid;
        match (self, target) {
            (Self::Any, _) => Ok(()),
            (_, FieldTarget::Group) => Err(Invalid("expected a terminal field")),
            (Self::Terminal, _) => Ok(()),
            (Self::Choice, FieldTarget::Choice { .. }) => Ok(()),
            _ => Err(Invalid("expected a list or combo box")),
        }
    }
}

impl JavaScriptAction {
    pub(super) fn for_field(field: &str, body: &str, kind: OperandKind) -> KrillaResult<Self> {
        if field.is_empty() {
            return Err(KrillaError::InvalidScriptArgument("expected a field name"));
        }
        let mut action = Self::new(format!(
            "(function (f) {{ {body} }})(this.getField({}));",
            literal(field)
        ))?;
        action.operands = Box::new([field.to_owned()]);
        action.operand_kind = kind;
        Ok(action)
    }
}
