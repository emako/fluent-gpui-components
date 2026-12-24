//! The public date stays Gregorian. The visible picker columns and page
//! boundaries are interpreted in the selected calendar, including leap months.
use super::{CalendarDate, MONTH_NAMES, MONTH_SHORT_NAMES, days_in_month};
use icu_calendar::{
    AnyCalendar, AnyCalendarKind as Kind, Date,
    options::{DateDifferenceOptions, DateDurationUnit},
    types::{DateDuration, DateFields},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarIdentifier {
    #[default]
    Gregorian,
    Hebrew,
    Hijri,
    Japanese,
    Julian,
    Korean,
    Persian,
    Taiwan,
    Thai,
    UmAlQura,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarFields {
    /// Continuous year used by the picker, including across Japanese eras.
    pub year: i32,
    pub era_year: i32,
    pub era: Option<String>,
    /// Ordinal month in this year (1–13), including intercalary months.
    pub month: u32,
    pub day: u32,
}
impl CalendarIdentifier {
    fn calendar(self) -> AnyCalendar {
        AnyCalendar::new(match self {
            Self::Gregorian | Self::Korean => Kind::Gregorian,
            Self::Hebrew => Kind::Hebrew,
            Self::Hijri => Kind::HijriTabularTypeIIFriday,
            Self::Japanese => Kind::Japanese,
            Self::Julian => Kind::Julian,
            Self::Persian => Kind::Persian,
            Self::Taiwan => Kind::Roc,
            Self::Thai => Kind::Buddhist,
            Self::UmAlQura => Kind::HijriUmmAlQura,
        })
    }
    fn year_offset(self) -> i32 {
        if self == Self::Korean { 2333 } else { 0 }
    }
    fn convert(self, d: CalendarDate) -> Date<AnyCalendar> {
        let d = CalendarDate::new(d.year.clamp(1, 9999), d.month, d.day);
        Date::try_new_iso(d.year, d.month as u8, d.day as u8)
            .expect("validated Gregorian date")
            .to_calendar(self.calendar())
    }
    fn date(self, year: i32, month: u32, day: u32) -> Option<Date<AnyCalendar>> {
        let mut fields = DateFields::default();
        fields.extended_year = Some(year.checked_sub(self.year_offset())?);
        fields.ordinal_month = Some(u8::try_from(month).ok()?);
        fields.day = Some(u8::try_from(day).ok()?);
        let date = Date::try_from_fields(fields, Default::default(), self.calendar()).ok()?;
        (u32::from(date.month().ordinal) == month && u32::from(date.day_of_month().0) == day)
            .then_some(date)
    }
    fn iso(date: Date<AnyCalendar>) -> Option<CalendarDate> {
        let iso = date.to_calendar(icu_calendar::Iso);
        let y = iso.year().extended_year();
        (1..=9999)
            .contains(&y)
            .then(|| CalendarDate::new(y, iso.month().ordinal.into(), iso.day_of_month().0.into()))
    }
    pub fn fields(self, d: CalendarDate) -> CalendarFields {
        if self == Self::Gregorian {
            return CalendarFields {
                year: d.year,
                era_year: d.year,
                era: None,
                month: d.month,
                day: d.day,
            };
        }
        let d = self.convert(d);
        CalendarFields {
            year: d.year().extended_year() + self.year_offset(),
            era_year: d.year().era_year_or_related_iso() + self.year_offset(),
            era: if self == Self::Korean {
                Some("dangi".into())
            } else {
                d.year().era().map(|y| y.era.to_string())
            },
            month: d.month().ordinal.into(),
            day: d.day_of_month().0.into(),
        }
    }
    pub fn to_gregorian(self, year: i32, month: u32, day: u32) -> Option<CalendarDate> {
        if self == Self::Gregorian {
            return (CalendarDate::is_valid(year, month, day) && year <= 9999)
                .then(|| CalendarDate::new(year, month, day));
        }
        Self::iso(self.date(year, month, day)?)
    }
    pub fn months_in_year(self, year: i32) -> u32 {
        if self != Self::Hebrew {
            return 12;
        }
        self.date(year, 1, 1)
            .map_or(12, |d| u32::from(d.months_in_year()))
    }
    pub fn days_in_month(self, year: i32, month: u32) -> u32 {
        if self == Self::Gregorian {
            return days_in_month(year, month);
        }
        self.date(year, month, 1)
            .map_or(0, |d| u32::from(d.days_in_month()))
    }
    pub fn shift_months(self, date: CalendarDate, months: i32) -> CalendarDate {
        if self == Self::Gregorian {
            return date.shift_months(months);
        }
        self.convert(date)
            .try_added_with_options(DateDuration::for_months(months), Default::default())
            .ok()
            .and_then(Self::iso)
            .unwrap_or(date)
    }
    pub fn shift_years(self, date: CalendarDate, years: i32) -> CalendarDate {
        if self == Self::Gregorian {
            return date.shift_months(years.saturating_mul(12));
        }
        self.convert(date)
            .try_added_with_options(DateDuration::for_years(years), Default::default())
            .ok()
            .and_then(Self::iso)
            .unwrap_or(date)
    }
    pub(crate) fn months_between(self, a: CalendarDate, b: CalendarDate) -> i32 {
        if self != Self::Hebrew {
            let a = self.fields(a);
            let b = self.fields(b);
            return (b.year - a.year) * 12 + b.month as i32 - a.month as i32;
        }
        let first = |d| self.convert(self.first_month_day(d));
        let mut options = DateDifferenceOptions::default();
        options.largest_unit = Some(DateDurationUnit::Months);
        let diff = first(a)
            .try_until_with_options(&first(b), options)
            .expect("one calendar");
        if diff.is_negative {
            -(diff.months as i32)
        } else {
            diff.months as i32
        }
    }
    pub(crate) fn first_month_day(self, d: CalendarDate) -> CalendarDate {
        d.shift_days(1 - self.fields(d).day as i32)
    }
    pub(crate) fn month_label(self, y: i32, m: u32, short: bool) -> String {
        let months: &[&str] = match self {
            Self::Hebrew if self.months_in_year(y) == 13 => &[
                "Tishri", "Heshvan", "Kislev", "Tevet", "Shevat", "Adar I", "Adar II", "Nisan",
                "Iyar", "Sivan", "Tammuz", "Av", "Elul",
            ],
            Self::Hebrew => &[
                "Tishri", "Heshvan", "Kislev", "Tevet", "Shevat", "Adar", "Nisan", "Iyar", "Sivan",
                "Tammuz", "Av", "Elul",
            ],
            Self::Hijri | Self::UmAlQura => &[
                "Muharram",
                "Safar",
                "Rabi I",
                "Rabi II",
                "Jumada I",
                "Jumada II",
                "Rajab",
                "Sha'ban",
                "Ramadan",
                "Shawwal",
                "Dhu al-Qadah",
                "Dhu al-Hijjah",
            ],
            Self::Persian => &[
                "Farvardin",
                "Ordibehesht",
                "Khordad",
                "Tir",
                "Mordad",
                "Shahrivar",
                "Mehr",
                "Aban",
                "Azar",
                "Dey",
                "Bahman",
                "Esfand",
            ],
            _ if short => &MONTH_SHORT_NAMES,
            _ => &MONTH_NAMES,
        };
        let name = months
            .get(m.saturating_sub(1) as usize)
            .copied()
            .unwrap_or("");
        if short && name.len() > 4 {
            m.to_string()
        } else {
            name.to_owned()
        }
    }
    pub(crate) fn year_label(self, date: CalendarDate) -> String {
        let parts = self.fields(date);
        if self == Self::Japanese
            && let Some(era) = parts.era
        {
            return format!("{} {}", era, parts.era_year);
        }
        parts.year.to_string()
    }
}
