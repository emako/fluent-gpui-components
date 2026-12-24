//! Input hints for the platform keyboard. Scopes do not filter hardware
//! keystrokes or pasted text. Validation belongs to before_text_changing.
use crate::controls::callbacks::UiEvent;
use gpui::{App, Autocapitalize, Global, TextInputAction, TextInputConfiguration, Window};
use std::rc::Rc;

/// Names correspond to Microsoft.UI.Xaml.Input.InputScopeNameValue.
/// GPUI only exposes a subset of keyboard capabilities. A platform adapter
/// can receive the full scope via InputScopeHandler without reading the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum InputScope {
    #[default]
    Default,
    Url,
    EmailSmtpAddress,
    PersonalFullName,
    CurrencyAmountAndSymbol,
    CurrencyAmount,
    DateMonthNumber,
    DateDayNumber,
    DateYear,
    Digits,
    Number,
    Password,
    TelephoneNumber,
    TelephoneCountryCode,
    TelephoneAreaCode,
    TelephoneLocalNumber,
    TimeHour,
    TimeMinutesOrSeconds,
    NumberFullWidth,
    AlphanumericHalfWidth,
    AlphanumericFullWidth,
    Hiragana,
    KatakanaHalfWidth,
    KatakanaFullWidth,
    Hanja,
    HangulHalfWidth,
    HangulFullWidth,
    Search,
    Formula,
    SearchIncremental,
    ChineseHalfWidth,
    ChineseFullWidth,
    NativeScript,
    Text,
    Chat,
    NameOrPhoneNumber,
    EmailNameOrAddress,
    Maps,
    NumericPassword,
    NumericPin,
    AlphanumericPin,
    FormulaNumber,
    ChatWithoutEmoji,
    Platform(TextInputConfiguration),
}
impl From<TextInputConfiguration> for InputScope {
    fn from(value: TextInputConfiguration) -> Self {
        Self::Platform(value)
    }
}
impl InputScope {
    pub fn is_sensitive(&self) -> bool {
        matches!(
            self,
            Self::Password | Self::NumericPin | Self::NumericPassword | Self::AlphanumericPin
        )
    }
    pub(super) fn effective(&self, secure: bool) -> Self {
        if secure && !self.is_sensitive() {
            Self::Password
        } else {
            self.clone()
        }
    }
    pub fn configuration(&self) -> TextInputConfiguration {
        use InputScope::*;
        let mut config = TextInputConfiguration::default();
        match self {
            Platform(c) => return c.clone(),
            Default => {}
            Url => config.input_action = TextInputAction::Go,
            Search | SearchIncremental | Maps => config.input_action = TextInputAction::Search,
            PersonalFullName => {
                config.input_action = TextInputAction::Next;
                config.autocapitalize = Autocapitalize::Words;
            }
            Text | Chat | ChatWithoutEmoji => {
                config.suggestions = true;
                config.autocapitalize = Autocapitalize::Sentences;
                config.input_action = if *self == Text {
                    TextInputAction::Enter
                } else {
                    TextInputAction::Send
                };
            }
            EmailSmtpAddress | EmailNameOrAddress | NameOrPhoneNumber | DateMonthNumber
            | DateDayNumber | DateYear | TimeHour | TimeMinutesOrSeconds | TelephoneAreaCode
            | TelephoneCountryCode | TelephoneLocalNumber => {
                config.input_action = TextInputAction::Next
            }
            Hiragana | KatakanaHalfWidth | KatakanaFullWidth | Hanja | HangulHalfWidth
            | HangulFullWidth | ChineseHalfWidth | ChineseFullWidth | NativeScript => {
                config.suggestions = true
            }
            AlphanumericHalfWidth
            | AlphanumericFullWidth
            | NumberFullWidth
            | Number
            | Digits
            | Formula
            | FormulaNumber
            | CurrencyAmount
            | CurrencyAmountAndSymbol
            | TelephoneNumber
            | NumericPassword
            | NumericPin
            | AlphanumericPin
            | Password => config.input_action = TextInputAction::Done,
        }
        config
    }
}

pub struct InputScopeHandler(UiEvent<InputScope>);
impl Global for InputScopeHandler {}
impl InputScopeHandler {
    pub fn install(cx: &mut App, f: impl Fn(InputScope, &mut Window, &mut App) + 'static) {
        cx.set_global(Self(Rc::new(f)));
    }
    pub(super) fn notify(scope: InputScope, w: &mut Window, cx: &mut App) {
        if let Some(handler) = cx.try_global::<Self>().map(|h| h.0.clone()) {
            w.defer(cx, move |w, cx| handler(scope, w, cx));
        }
    }
}
