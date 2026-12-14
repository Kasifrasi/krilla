//! Actions attached to one widget rather than to its entire field.

use pdf_writer::Name;

use crate::action::{Action, JavaScriptAction};
use crate::configure::{PdfVersion, ValidationError};
use crate::error::KrillaResult;
use crate::serialize::SerializeContext;
use crate::surface::Location;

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
    /// Append a native or script action to this widget action. See [Action::then].
    pub fn then(self, next: impl Into<Action>) -> Self {
        let first = match self {
            Self::Action(action) => action,
            Self::Script(script) => script.into(),
        };
        Self::Action(first.then(next))
    }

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
            Self::Action(action) => action.serialize(sc, scripts, writer, location),
            Self::Script(script) => script.serialize(sc, scripts, writer),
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
    /// [activation action](super::WidgetAnnotation::set_action_activate).
    pub mouse_release: Option<WidgetAction>,
    /// Widget receives keyboard focus.
    pub focus: Option<WidgetAction>,
    /// Widget loses keyboard focus.
    pub blur: Option<WidgetAction>,
    /// The page containing this widget is opened (PDF 1.5+).
    pub page_open: Option<WidgetAction>,
    /// The page containing this widget is closed (PDF 1.5+).
    pub page_close: Option<WidgetAction>,
    /// The page containing this widget becomes visible (PDF 1.5+).
    pub page_visible: Option<WidgetAction>,
    /// The page containing this widget is no longer visible (PDF 1.5+).
    pub page_invisible: Option<WidgetAction>,
}

impl WidgetActions {
    pub(crate) fn write(
        &self,
        actions: &mut pdf_writer::writers::AdditionalActions<'_>,
        sc: &mut SerializeContext,
        scripts: &mut pdf_writer::Chunk,
        location: Option<Location>,
    ) -> KrillaResult<()> {
        if sc.serialize_settings().pdf_version() < PdfVersion::Pdf15
            && (self.page_open.is_some()
                || self.page_close.is_some()
                || self.page_visible.is_some()
                || self.page_invisible.is_some())
        {
            return Err(crate::error::KrillaError::InvalidWidget(
                "widget page events require PDF 1.5",
            ));
        }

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
        if let Some(action) = &self.page_open {
            write(action, actions.annot_page_open())?;
        }
        if let Some(action) = &self.page_close {
            // pdf-writer 1aa52ae's annot_page_close writes /PV instead of /PC.
            write(action, actions.insert(Name(b"PC")).start())?;
        }
        if let Some(action) = &self.page_visible {
            write(action, actions.annot_page_visible())?;
        }
        if let Some(action) = &self.page_invisible {
            write(action, actions.annot_page_invisible())?;
        }
        Ok(())
    }
}
