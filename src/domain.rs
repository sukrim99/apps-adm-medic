use std::sync::atomic::{AtomicI32, Ordering};

use chrono::{Datelike, Duration, NaiveDate, Utc, Weekday};
use serde::{Deserialize, Serialize};

static TIMEZONE_OFFSET_HOURS: AtomicI32 = AtomicI32::new(7);

pub fn set_timezone_offset_hours(hours: i32) {
    TIMEZONE_OFFSET_HOURS.store(hours.clamp(-12, 14), Ordering::Release);
}

pub fn timezone_offset_hours() -> i32 {
    TIMEZONE_OFFSET_HOURS.load(Ordering::Acquire)
}

pub fn timezone_label_for_offset(offset: i32) -> String {
    match offset.clamp(-12, 14) {
        7 => "WIB".to_string(),
        8 => "WITA".to_string(),
        9 => "WIT".to_string(),
        0 => "UTC".to_string(),
        o if o > 0 => format!("UTC+{o}"),
        o => format!("UTC{o}"),
    }
}

pub fn timezone_label() -> String {
    timezone_label_for_offset(timezone_offset_hours())
}

pub fn format_offset_suffix(offset: i32) -> String {
    let clamped = offset.clamp(-12, 14);
    let sign = if clamped < 0 { '-' } else { '+' };
    let abs = clamped.unsigned_abs();
    format!("{sign}{abs:02}:00")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UserId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PatientId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VisitId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MedicineId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Admin,
    Receptionist,
    Assistant,
    Doctor,
}

impl Role {
    pub const ALL: [Role; 4] = [
        Role::Admin,
        Role::Receptionist,
        Role::Assistant,
        Role::Doctor,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "ADMIN",
            Role::Receptionist => "RECEPTIONIST",
            Role::Assistant => "ASSISTANT",
            Role::Doctor => "DOCTOR",
        }
    }

    pub fn display_id(self) -> &'static str {
        match self {
            Role::Admin => "Admin",
            Role::Receptionist => "Resepsionis",
            Role::Assistant => "Asisten",
            Role::Doctor => "Dokter",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "ADMIN" => Some(Role::Admin),
            "RECEPTIONIST" => Some(Role::Receptionist),
            "ASSISTANT" => Some(Role::Assistant),
            "DOCTOR" => Some(Role::Doctor),
            _ => None,
        }
    }

    pub fn can_manage_users(self) -> bool {
        match self {
            Role::Admin | Role::Doctor => true,
            Role::Receptionist | Role::Assistant => false,
        }
    }

    pub fn can_view_settings(self) -> bool {
        match self {
            Role::Admin | Role::Doctor => true,
            Role::Receptionist | Role::Assistant => false,
        }
    }

    pub fn can_edit_settings(self) -> bool {
        match self {
            Role::Admin | Role::Doctor => true,
            Role::Receptionist | Role::Assistant => false,
        }
    }

    pub fn can_register_patient(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Assistant | Role::Receptionist => true,
        }
    }

    pub fn can_view_patients(self) -> bool {
        match self {
            Role::Admin | Role::Receptionist | Role::Assistant | Role::Doctor => true,
        }
    }

    pub fn can_input_vitals(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Assistant => true,
            Role::Receptionist => false,
        }
    }

    pub fn can_write_emr(self) -> bool {
        match self {
            Role::Admin | Role::Doctor => true,
            Role::Receptionist | Role::Assistant => false,
        }
    }

    pub fn can_view_emr_history(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Assistant => true,
            Role::Receptionist => false,
        }
    }

    pub fn can_manage_pharmacy(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Assistant => true,
            Role::Receptionist => false,
        }
    }

    pub fn can_view_pharmacy(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Assistant => true,
            Role::Receptionist => false,
        }
    }

    pub fn can_dispense_medicine(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Assistant => true,
            Role::Receptionist => false,
        }
    }

    pub fn can_use_billing(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Assistant | Role::Receptionist => true,
        }
    }

    pub fn can_view_billing(self) -> bool {
        match self {
            Role::Admin | Role::Receptionist | Role::Assistant | Role::Doctor => true,
        }
    }

    pub fn can_view_reports(self) -> bool {
        match self {
            Role::Admin | Role::Receptionist | Role::Assistant | Role::Doctor => true,
        }
    }

    pub fn can_issue_letters(self) -> bool {
        match self {
            Role::Admin | Role::Doctor => true,
            Role::Receptionist | Role::Assistant => false,
        }
    }

    pub fn can_view_visits_report(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Assistant | Role::Receptionist => true,
        }
    }

    pub fn can_view_revenue_report(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Assistant | Role::Receptionist => true,
        }
    }

    pub fn can_view_stock_report(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Assistant => true,
            Role::Receptionist => false,
        }
    }

    pub fn can_manage_backup(self) -> bool {
        match self {
            Role::Admin | Role::Doctor => true,
            Role::Receptionist | Role::Assistant => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VisitStatus {
    Registered,
    VitalsDone,
    Examined,
    Dispensed,
    Paid,
    Cancelled,
}

impl VisitStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            VisitStatus::Registered => "REGISTERED",
            VisitStatus::VitalsDone => "VITALS_DONE",
            VisitStatus::Examined => "EXAMINED",
            VisitStatus::Dispensed => "DISPENSED",
            VisitStatus::Paid => "PAID",
            VisitStatus::Cancelled => "CANCELLED",
        }
    }

    pub fn display_id(self) -> &'static str {
        match self {
            VisitStatus::Registered => "Baru Daftar",
            VisitStatus::VitalsDone => "Siap Periksa Dokter",
            VisitStatus::Examined => "Ambil Obat",
            VisitStatus::Dispensed => "Siap Bayar",
            VisitStatus::Paid => "Selesai",
            VisitStatus::Cancelled => "Dibatalkan",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "REGISTERED" => Some(VisitStatus::Registered),
            "VITALS_DONE" => Some(VisitStatus::VitalsDone),
            "EXAMINED" => Some(VisitStatus::Examined),
            "DISPENSED" => Some(VisitStatus::Dispensed),
            "PAID" => Some(VisitStatus::Paid),
            "CANCELLED" => Some(VisitStatus::Cancelled),
            _ => None,
        }
    }

    pub fn badge_class(self) -> &'static str {
        match self {
            VisitStatus::Registered => "badge-info",
            VisitStatus::VitalsDone => "badge-brand",
            VisitStatus::Examined => "badge-info",
            VisitStatus::Dispensed => "badge-warning",
            VisitStatus::Paid => "badge-success",
            VisitStatus::Cancelled => "badge-danger",
        }
    }

    pub fn can_transition_to(self, next: VisitStatus) -> bool {
        match (self, next) {
            (
                VisitStatus::Registered,
                VisitStatus::VitalsDone
                | VisitStatus::Examined
                | VisitStatus::Dispensed
                | VisitStatus::Cancelled,
            ) => true,
            (
                VisitStatus::VitalsDone,
                VisitStatus::Examined | VisitStatus::Dispensed | VisitStatus::Cancelled,
            ) => true,
            (VisitStatus::Examined, VisitStatus::Dispensed | VisitStatus::Cancelled) => true,
            (VisitStatus::Dispensed, VisitStatus::Paid | VisitStatus::Cancelled) => true,
            (VisitStatus::Registered, VisitStatus::Registered | VisitStatus::Paid)
            | (
                VisitStatus::VitalsDone,
                VisitStatus::Registered | VisitStatus::VitalsDone | VisitStatus::Paid,
            )
            | (
                VisitStatus::Examined,
                VisitStatus::Registered
                | VisitStatus::VitalsDone
                | VisitStatus::Examined
                | VisitStatus::Paid,
            )
            | (
                VisitStatus::Dispensed,
                VisitStatus::Registered
                | VisitStatus::VitalsDone
                | VisitStatus::Examined
                | VisitStatus::Dispensed,
            )
            | (
                VisitStatus::Paid,
                VisitStatus::Registered
                | VisitStatus::VitalsDone
                | VisitStatus::Examined
                | VisitStatus::Dispensed
                | VisitStatus::Paid
                | VisitStatus::Cancelled,
            )
            | (
                VisitStatus::Cancelled,
                VisitStatus::Registered
                | VisitStatus::VitalsDone
                | VisitStatus::Examined
                | VisitStatus::Dispensed
                | VisitStatus::Paid
                | VisitStatus::Cancelled,
            ) => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PrescriptionStatus {
    Pending,
    Dispensed,
    Cancelled,
}

impl PrescriptionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            PrescriptionStatus::Pending => "PENDING",
            PrescriptionStatus::Dispensed => "DISPENSED",
            PrescriptionStatus::Cancelled => "CANCELLED",
        }
    }

    pub fn display_id(self) -> &'static str {
        match self {
            PrescriptionStatus::Pending => "Menunggu Obat",
            PrescriptionStatus::Dispensed => "Sudah Diserahkan",
            PrescriptionStatus::Cancelled => "Dibatalkan",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "PENDING" => Some(PrescriptionStatus::Pending),
            "DISPENSED" => Some(PrescriptionStatus::Dispensed),
            "CANCELLED" => Some(PrescriptionStatus::Cancelled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InvoiceStatus {
    Unpaid,
    Paid,
    Void,
}

impl InvoiceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            InvoiceStatus::Unpaid => "UNPAID",
            InvoiceStatus::Paid => "PAID",
            InvoiceStatus::Void => "VOID",
        }
    }

    pub fn display_id(self) -> &'static str {
        match self {
            InvoiceStatus::Unpaid => "Belum Lunas",
            InvoiceStatus::Paid => "Lunas",
            InvoiceStatus::Void => "Dibatalkan",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "UNPAID" => Some(InvoiceStatus::Unpaid),
            "PAID" => Some(InvoiceStatus::Paid),
            "VOID" => Some(InvoiceStatus::Void),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaymentMethod {
    Cash,
    Qris,
    Transfer,
}

impl PaymentMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            PaymentMethod::Cash => "CASH",
            PaymentMethod::Qris => "QRIS",
            PaymentMethod::Transfer => "TRANSFER",
        }
    }

    pub fn display_id(self) -> &'static str {
        match self {
            PaymentMethod::Cash => "Tunai",
            PaymentMethod::Qris => "QRIS",
            PaymentMethod::Transfer => "Transfer",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "CASH" => Some(PaymentMethod::Cash),
            "QRIS" => Some(PaymentMethod::Qris),
            "TRANSFER" => Some(PaymentMethod::Transfer),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LetterType {
    SickLeave,
    HealthCert,
    Referral,
}

impl LetterType {
    pub fn as_str(self) -> &'static str {
        match self {
            LetterType::SickLeave => "SICK_LEAVE",
            LetterType::HealthCert => "HEALTH_CERT",
            LetterType::Referral => "REFERRAL",
        }
    }

    pub fn prefix(self) -> &'static str {
        match self {
            LetterType::SickLeave => "SKD",
            LetterType::HealthCert => "SKS",
            LetterType::Referral => "SRJ",
        }
    }

    pub fn display_id(self) -> &'static str {
        match self {
            LetterType::SickLeave => "Surat Keterangan Sakit",
            LetterType::HealthCert => "Surat Keterangan Sehat",
            LetterType::Referral => "Surat Rujukan",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "SICK_LEAVE" => Some(LetterType::SickLeave),
            "HEALTH_CERT" => Some(LetterType::HealthCert),
            "REFERRAL" => Some(LetterType::Referral),
            _ => None,
        }
    }
}

pub fn now_wib() -> String {
    let offset = timezone_offset_hours();
    let dt = Utc::now() + Duration::hours(i64::from(offset));
    format!(
        "{}{}",
        dt.format("%Y-%m-%dT%H:%M:%S"),
        format_offset_suffix(offset)
    )
}

pub fn now_wib_plus_hours(hours: i64) -> String {
    let offset = timezone_offset_hours();
    let dt = Utc::now() + Duration::hours(i64::from(offset) + hours);
    format!(
        "{}{}",
        dt.format("%Y-%m-%dT%H:%M:%S"),
        format_offset_suffix(offset)
    )
}

pub fn today_wib() -> String {
    let offset = timezone_offset_hours();
    (Utc::now() + Duration::hours(i64::from(offset)))
        .format("%Y-%m-%d")
        .to_string()
}

pub fn today_wib_plus_days(days: i64) -> String {
    let offset = timezone_offset_hours();
    (Utc::now() + Duration::hours(i64::from(offset)) + Duration::days(days))
        .format("%Y-%m-%d")
        .to_string()
}

pub fn format_rupiah(amount: i64) -> String {
    let neg = amount < 0;
    let digits = amount.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 4);
    for (i, ch) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    let formatted: String = out.chars().rev().collect();
    if neg {
        format!("-Rp {formatted}")
    } else {
        format!("Rp {formatted}")
    }
}

fn short_month_id(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "Mei",
        6 => "Jun",
        7 => "Jul",
        8 => "Agu",
        9 => "Sep",
        10 => "Okt",
        11 => "Nov",
        12 => "Des",
        _ => "",
    }
}

pub fn today_display_id() -> String {
    let offset = timezone_offset_hours();
    let dt = Utc::now() + Duration::hours(i64::from(offset));
    let weekday = match dt.weekday() {
        Weekday::Mon => "Senin",
        Weekday::Tue => "Selasa",
        Weekday::Wed => "Rabu",
        Weekday::Thu => "Kamis",
        Weekday::Fri => "Jumat",
        Weekday::Sat => "Sabtu",
        Weekday::Sun => "Minggu",
    };
    format!(
        "{weekday}, {} {} {}",
        dt.day(),
        short_month_id(dt.month()),
        dt.year()
    )
}

pub fn format_date_short_id(iso_date: &str) -> String {
    let date_part = iso_date.trim().get(..10).unwrap_or(iso_date.trim());
    match NaiveDate::parse_from_str(date_part, "%Y-%m-%d") {
        Ok(d) => format!("{:02} {} {}", d.day(), short_month_id(d.month()), d.year()),
        Err(_) => iso_date.to_string(),
    }
}

pub fn format_time_wib(iso_ts: &str) -> String {
    let trimmed = iso_ts.trim();
    match trimmed.get(11..16) {
        Some(hhmm)
            if hhmm.len() == 5
                && hhmm.as_bytes()[2] == b':'
                && hhmm.as_bytes()[0].is_ascii_digit()
                && hhmm.as_bytes()[1].is_ascii_digit()
                && hhmm.as_bytes()[3].is_ascii_digit()
                && hhmm.as_bytes()[4].is_ascii_digit() =>
        {
            format!("{hhmm} {}", timezone_label())
        }
        _ => "-".to_string(),
    }
}

pub fn calculate_age_years(birth_date: &str, today: &str) -> Option<i64> {
    let dob = NaiveDate::parse_from_str(birth_date.trim(), "%Y-%m-%d").ok()?;
    let now = NaiveDate::parse_from_str(today.trim(), "%Y-%m-%d").ok()?;
    if dob > now {
        return None;
    }
    let mut years = i64::from(now.year() - dob.year());
    if (now.month(), now.day()) < (dob.month(), dob.day()) {
        years -= 1;
    }
    Some(years.max(0))
}

pub fn format_gender_age(gender: &str, birth_date: &str, today: &str) -> String {
    let g = if gender.trim().eq_ignore_ascii_case("P") {
        "P"
    } else {
        "L"
    };
    match calculate_age_years(birth_date, today) {
        Some(age) => format!("({g}, {age} th)"),
        None => format!("({g})"),
    }
}

pub fn format_gender_age_long(gender: &str, birth_date: &str, today: &str) -> String {
    let g = if gender.trim().eq_ignore_ascii_case("P") {
        "Perempuan"
    } else {
        "Laki-laki"
    };
    match calculate_age_years(birth_date, today) {
        Some(age) => format!("({g}, {age} tahun)"),
        None => format!("({g})"),
    }
}

pub fn patient_initials(full_name: &str) -> String {
    let mut out = String::with_capacity(2);
    for word in full_name.split_whitespace() {
        if let Some(ch) = word.chars().find(|c| c.is_alphanumeric()) {
            for upper in ch.to_uppercase() {
                if out.chars().count() < 2 {
                    out.push(upper);
                }
            }
        }
        if out.chars().count() >= 2 {
            break;
        }
    }
    if out.is_empty() {
        "PS".to_string()
    } else {
        out
    }
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visit_status_valid_transitions() {
        assert!(VisitStatus::Registered.can_transition_to(VisitStatus::VitalsDone));
        assert!(VisitStatus::Registered.can_transition_to(VisitStatus::Examined));
        assert!(VisitStatus::VitalsDone.can_transition_to(VisitStatus::Examined));
        assert!(VisitStatus::Examined.can_transition_to(VisitStatus::Dispensed));
        assert!(VisitStatus::Dispensed.can_transition_to(VisitStatus::Paid));
        assert!(VisitStatus::Registered.can_transition_to(VisitStatus::Cancelled));
        assert!(VisitStatus::Dispensed.can_transition_to(VisitStatus::Cancelled));
    }

    #[test]
    fn visit_status_invalid_transitions() {
        assert!(!VisitStatus::Registered.can_transition_to(VisitStatus::Paid));
        assert!(!VisitStatus::VitalsDone.can_transition_to(VisitStatus::Paid));
        assert!(!VisitStatus::Examined.can_transition_to(VisitStatus::Paid));
        assert!(!VisitStatus::Paid.can_transition_to(VisitStatus::Cancelled));
        assert!(!VisitStatus::Cancelled.can_transition_to(VisitStatus::Registered));
    }

    #[test]
    fn role_permissions_match_matrix() {
        for role in [Role::Admin, Role::Doctor] {
            assert!(role.can_manage_users());
            assert!(role.can_view_settings());
            assert!(role.can_edit_settings());
            assert!(role.can_register_patient());
            assert!(role.can_input_vitals());
            assert!(role.can_write_emr());
            assert!(role.can_view_emr_history());
            assert!(role.can_manage_pharmacy());
            assert!(role.can_view_pharmacy());
            assert!(role.can_dispense_medicine());
            assert!(role.can_use_billing());
            assert!(role.can_view_billing());
            assert!(role.can_issue_letters());
            assert!(role.can_view_visits_report());
            assert!(role.can_view_revenue_report());
            assert!(role.can_view_stock_report());
            assert!(role.can_manage_backup());
        }

        assert!(!Role::Assistant.can_manage_users());
        assert!(!Role::Assistant.can_view_settings());
        assert!(!Role::Assistant.can_edit_settings());
        assert!(Role::Assistant.can_register_patient());
        assert!(Role::Assistant.can_input_vitals());
        assert!(!Role::Assistant.can_write_emr());
        assert!(Role::Assistant.can_view_emr_history());
        assert!(Role::Assistant.can_manage_pharmacy());
        assert!(Role::Assistant.can_view_pharmacy());
        assert!(Role::Assistant.can_dispense_medicine());
        assert!(Role::Assistant.can_use_billing());
        assert!(!Role::Assistant.can_issue_letters());
        assert!(Role::Assistant.can_view_visits_report());
        assert!(Role::Assistant.can_view_revenue_report());
        assert!(Role::Assistant.can_view_stock_report());
        assert!(!Role::Assistant.can_manage_backup());

        assert!(!Role::Receptionist.can_manage_users());
        assert!(!Role::Receptionist.can_view_settings());
        assert!(!Role::Receptionist.can_edit_settings());
        assert!(Role::Receptionist.can_register_patient());
        assert!(!Role::Receptionist.can_input_vitals());
        assert!(!Role::Receptionist.can_write_emr());
        assert!(!Role::Receptionist.can_view_emr_history());
        assert!(!Role::Receptionist.can_manage_pharmacy());
        assert!(!Role::Receptionist.can_view_pharmacy());
        assert!(!Role::Receptionist.can_dispense_medicine());
        assert!(Role::Receptionist.can_use_billing());
        assert!(!Role::Receptionist.can_issue_letters());
        assert!(Role::Receptionist.can_view_visits_report());
        assert!(Role::Receptionist.can_view_revenue_report());
        assert!(!Role::Receptionist.can_view_stock_report());
        assert!(!Role::Receptionist.can_manage_backup());
    }

    #[test]
    fn wib_timestamp_format_contains_offset() {
        assert_eq!(timezone_offset_hours(), 7);
        assert_eq!(timezone_label(), "WIB");
        assert!(now_wib().ends_with("+07:00"));
        assert_eq!(today_wib().len(), 10);
        assert_eq!(today_wib_plus_days(60).len(), 10);
    }

    #[test]
    fn timezone_offset_pure_helpers_format_labels_and_suffixes() {
        assert_eq!(format_offset_suffix(7), "+07:00");
        assert_eq!(timezone_label_for_offset(7), "WIB");

        assert_eq!(format_offset_suffix(8), "+08:00");
        assert_eq!(timezone_label_for_offset(8), "WITA");

        assert_eq!(format_offset_suffix(9), "+09:00");
        assert_eq!(timezone_label_for_offset(9), "WIT");

        assert_eq!(format_offset_suffix(0), "+00:00");
        assert_eq!(timezone_label_for_offset(0), "UTC");

        assert_eq!(format_offset_suffix(-5), "-05:00");
        assert_eq!(timezone_label_for_offset(-5), "UTC-5");

        assert_eq!(format_offset_suffix(5), "+05:00");
        assert_eq!(timezone_label_for_offset(5), "UTC+5");

        // Bounds clamped safely to [-12, 14]
        assert_eq!(format_offset_suffix(-99), "-12:00");
        assert_eq!(timezone_label_for_offset(-99), "UTC-12");
        assert_eq!(format_offset_suffix(99), "+14:00");
        assert_eq!(timezone_label_for_offset(99), "UTC+14");
    }

    #[test]
    fn format_rupiah_uses_indonesian_dots() {
        assert_eq!(format_rupiah(0), "Rp 0");
        assert_eq!(format_rupiah(500), "Rp 500");
        assert_eq!(format_rupiah(15000), "Rp 15.000");
        assert_eq!(format_rupiah(1250000), "Rp 1.250.000");
    }

    #[test]
    fn visit_status_parse_and_badge_class() {
        assert_eq!(
            VisitStatus::parse("REGISTERED"),
            Some(VisitStatus::Registered)
        );
        assert_eq!(VisitStatus::parse("paid"), Some(VisitStatus::Paid));
        assert_eq!(VisitStatus::parse("UNKNOWN"), None);
        assert_eq!(VisitStatus::Examined.badge_class(), "badge-info");
        assert_eq!(VisitStatus::Dispensed.badge_class(), "badge-warning");
        assert_ne!(
            VisitStatus::Examined.badge_class(),
            VisitStatus::Dispensed.badge_class()
        );
        assert_eq!(VisitStatus::Paid.badge_class(), "badge-success");
        assert_eq!(VisitStatus::Cancelled.badge_class(), "badge-danger");
    }

    #[test]
    fn prescription_invoice_and_payment_enums_parse() {
        assert_eq!(
            PrescriptionStatus::parse("PENDING"),
            Some(PrescriptionStatus::Pending)
        );
        assert_eq!(PrescriptionStatus::Dispensed.as_str(), "DISPENSED");
        assert_eq!(PrescriptionStatus::parse("X"), None);

        assert_eq!(InvoiceStatus::parse("PAID"), Some(InvoiceStatus::Paid));
        assert_eq!(InvoiceStatus::Unpaid.display_id(), "Belum Lunas");
        assert_eq!(InvoiceStatus::parse("X"), None);

        assert_eq!(PaymentMethod::parse("qris"), Some(PaymentMethod::Qris));
        assert_eq!(PaymentMethod::Cash.display_id(), "Tunai");
        assert_eq!(PaymentMethod::Transfer.as_str(), "TRANSFER");
        assert_eq!(PaymentMethod::parse("CARD"), None);
    }

    #[test]
    fn letter_type_and_phase3_role_permissions() {
        assert_eq!(LetterType::parse("SICK_LEAVE"), Some(LetterType::SickLeave));
        assert_eq!(LetterType::SickLeave.prefix(), "SKD");
        assert_eq!(LetterType::HealthCert.prefix(), "SKS");
        assert_eq!(LetterType::Referral.prefix(), "SRJ");
        assert_eq!(LetterType::parse("INVALID"), None);

        assert!(Role::Doctor.can_issue_letters());
        assert!(Role::Admin.can_issue_letters());
        assert!(!Role::Assistant.can_issue_letters());
        assert!(!Role::Receptionist.can_issue_letters());
        assert!(Role::Receptionist.can_view_revenue_report());
        assert!(!Role::Receptionist.can_view_stock_report());
        assert!(Role::Assistant.can_view_stock_report());
        assert!(Role::Assistant.can_view_visits_report());
        assert!(Role::Assistant.can_view_revenue_report());
        assert!(Role::Admin.can_manage_backup());
        assert!(Role::Doctor.can_manage_backup());
        assert!(!Role::Assistant.can_manage_backup());
        assert!(!Role::Receptionist.can_manage_backup());
    }

    #[test]
    fn formats_dates_times_ages_and_initials_for_stitch_ui() {
        assert_eq!(format_date_short_id("2026-12-22"), "22 Des 2026");
        assert_eq!(
            format_date_short_id("2026-08-05T10:15:00+07:00"),
            "05 Agu 2026"
        );
        assert_eq!(format_date_short_id("bukan-tanggal"), "bukan-tanggal");

        assert_eq!(format_time_wib("2026-12-22T08:15:30+07:00"), "08:15 WIB");
        assert_eq!(format_time_wib("bad"), "-");

        assert_eq!(calculate_age_years("1992-05-14", "2026-12-22"), Some(34));
        assert_eq!(calculate_age_years("1992-12-23", "2026-12-22"), Some(33));
        assert_eq!(calculate_age_years("2027-01-01", "2026-12-22"), None);

        assert_eq!(
            format_gender_age("P", "1992-05-14", "2026-12-22"),
            "(P, 34 th)"
        );
        assert_eq!(
            format_gender_age_long("L", "1974-01-10", "2026-12-22"),
            "(Laki-laki, 52 tahun)"
        );
        assert_eq!(format_gender_age("L", "invalid", "2026-12-22"), "(L)");

        assert_eq!(patient_initials("Dewi Lestari"), "DL");
        assert_eq!(patient_initials("Siti"), "S");
        assert_eq!(patient_initials("dr. Hendra Wijaya"), "DH");
        assert_eq!(patient_initials("   "), "PS");
    }
}
