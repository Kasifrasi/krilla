//! Actions attached to one widget rather than to its entire field.
use super::*;

/// A widget can invoke an existing PDF action or an embedded script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WidgetAction {
    /// A link, destination or form action.
    Action(Action),
    /// JavaScript supplied by the caller.
    Script(JavaScriptAction),
}

impl From<Action> for WidgetAction {
    fn from(action: Action) -> Self {
        Self::Action(action)
    }
}
impl From<JavaScriptAction> for WidgetAction {
    fn from(action: JavaScriptAction) -> Self {
        Self::Script(action)
    }
}

impl WidgetAction {
    pub(super) fn write_activation(
        &self,
        widget: &mut pdf_writer::writers::Annotation<'_>,
        events: Option<&WidgetActions>,
        sc: &mut SerializeContext,
        scripts: &mut pdf_writer::Chunk,
        location: Option<Location>,
    ) -> KrillaResult<()> {
        // ISO 32000-1, Table 194: /A takes precedence over /AA /U.
        // Do not silently serialize an unreachable mouse-release handler.
        if events.is_some_and(|events| events.mouse_release.is_some()) {
            return Err(crate::error::KrillaError::InvalidWidget(
                "activation (/A) conflicts with mouse release (/AA /U)",
            ));
        }
        sc.register_validation_error(ValidationError::ContainsWidgetActivation(location));
        self.write(widget.action(), sc, scripts, location)
    }

    fn write(
        &self,
        writer: pdf_writer::writers::Action<'_>,
        sc: &mut SerializeContext,
        scripts: &mut pdf_writer::Chunk,
        location: Option<Location>,
    ) -> KrillaResult<()> {
        match self {
            Self::Action(action) => action.serialize(sc, writer, location),
            Self::Script(script) => {
                script.serialize(sc, scripts, writer);
                Ok(())
            }
        }
    }
}

/// Additional per-widget events (`/AA`). Unset entries are omitted entirely.
/// A viewer may ignore individual events or disable JavaScript.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct WidgetActions {
    /// Pointer enters the widget.
    pub mouse_enter: Option<WidgetAction>,
    /// Pointer leaves the widget.
    pub mouse_exit: Option<WidgetAction>,
    /// Mouse button is pressed.
    pub mouse_press: Option<WidgetAction>,
    /// Mouse button is released. Cannot be combined with a primary
    /// [activation action](WidgetAnnotation::set_action_activate).
    pub mouse_release: Option<WidgetAction>,
    /// Widget receives keyboard focus.
    pub focus: Option<WidgetAction>,
    /// Widget loses keyboard focus.
    pub blur: Option<WidgetAction>,
}

impl WidgetActions {
    pub(crate) fn write(
        &self,
        actions: &mut pdf_writer::writers::AdditionalActions<'_>,
        sc: &mut SerializeContext,
        scripts: &mut pdf_writer::Chunk,
        location: Option<Location>,
    ) -> KrillaResult<()> {
        sc.register_validation_error(ValidationError::ContainsAdditionalActions(location));
        let mut write = |action: &WidgetAction, writer: pdf_writer::writers::Action<'_>| {
            action.write(writer, sc, scripts, location)
        };
        if let Some(action) = &self.mouse_enter {
            write(action, actions.annot_curser_enter())?;
        }
        if let Some(action) = &self.mouse_exit {
            write(action, actions.annot_cursor_exit())?;
        }
        if let Some(action) = &self.mouse_press {
            write(action, actions.annot_mouse_press())?;
        }
        if let Some(action) = &self.mouse_release {
            write(action, actions.annot_mouse_release())?;
        }
        if let Some(action) = &self.focus {
            write(action, actions.widget_focus())?;
        }
        if let Some(action) = &self.blur {
            write(action, actions.widget_focus_loss())?;
        }
        Ok(())
    }
}
