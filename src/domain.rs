use chrono::{Datelike, Duration, Utc};
use serde::{Deserialize, Serialize};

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
            Role::Admin => true,
            Role::Receptionist | Role::Assistant | Role::Doctor => false,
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
            Role::Admin => true,
            Role::Receptionist | Role::Assistant | Role::Doctor => false,
        }
    }

    pub fn can_register_patient(self) -> bool {
        match self {
            Role::Admin | Role::Receptionist | Role::Assistant => true,
            Role::Doctor => false,
        }
    }

    pub fn can_view_patients(self) -> bool {
        match self {
            Role::Admin | Role::Receptionist | Role::Assistant | Role::Doctor => true,
        }
    }

    pub fn can_input_vitals(self) -> bool {
        match self {
            Role::Admin | Role::Assistant | Role::Doctor => true,
            Role::Receptionist => false,
        }
    }

    pub fn can_write_emr(self) -> bool {
        match self {
            Role::Doctor => true,
            Role::Admin | Role::Receptionist | Role::Assistant => false,
        }
    }

    pub fn can_manage_pharmacy(self) -> bool {
        match self {
            Role::Admin | Role::Assistant => true,
            Role::Receptionist | Role::Doctor => false,
        }
    }

    pub fn can_view_pharmacy(self) -> bool {
        match self {
            Role::Admin | Role::Assistant | Role::Doctor => true,
            Role::Receptionist => false,
        }
    }

    pub fn can_dispense_medicine(self) -> bool {
        match self {
            Role::Admin | Role::Assistant | Role::Doctor => true,
            Role::Receptionist => false,
        }
    }

    pub fn can_use_billing(self) -> bool {
        match self {
            Role::Admin | Role::Receptionist | Role::Assistant => true,
            Role::Doctor => false,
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
            Role::Doctor => true,
            Role::Admin | Role::Receptionist | Role::Assistant => false,
        }
    }

    pub fn can_view_visits_report(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Receptionist => true,
            Role::Assistant => false,
        }
    }

    pub fn can_view_revenue_report(self) -> bool {
        match self {
            Role::Admin | Role::Doctor | Role::Receptionist => true,
            Role::Assistant => false,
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
            Role::Admin => true,
            Role::Receptionist | Role::Assistant | Role::Doctor => false,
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
            VisitStatus::VitalsDone => "badge-warning",
            VisitStatus::Examined => "badge-brand",
            VisitStatus::Dispensed => "badge-info",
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
    (Utc::now() + Duration::hours(7))
        .format("%Y-%m-%dT%H:%M:%S+07:00")
        .to_string()
}

pub fn now_wib_plus_hours(hours: i64) -> String {
    (Utc::now() + Duration::hours(7 + hours))
        .format("%Y-%m-%dT%H:%M:%S+07:00")
        .to_string()
}

pub fn today_wib() -> String {
    (Utc::now() + Duration::hours(7))
        .format("%Y-%m-%d")
        .to_string()
}

pub fn today_wib_plus_days(days: i64) -> String {
    (Utc::now() + Duration::hours(7) + Duration::days(days))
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

pub fn today_display_id() -> String {
    let dt = Utc::now() + Duration::hours(7);
    let month = match dt.month() {
        1 => "Januari",
        2 => "Februari",
        3 => "Maret",
        4 => "April",
        5 => "Mei",
        6 => "Juni",
        7 => "Juli",
        8 => "Agustus",
        9 => "September",
        10 => "Oktober",
        11 => "November",
        12 => "Desember",
        _ => "",
    };
    format!("{} {} {}", dt.day(), month, dt.year())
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
        assert!(Role::Admin.can_manage_users());
        assert!(!Role::Doctor.can_manage_users());
        assert!(Role::Doctor.can_write_emr());
        assert!(!Role::Admin.can_write_emr());
        assert!(!Role::Receptionist.can_input_vitals());
        assert!(Role::Assistant.can_input_vitals());
        assert!(Role::Receptionist.can_use_billing());
        assert!(!Role::Doctor.can_use_billing());
    }

    #[test]
    fn wib_timestamp_format_contains_offset() {
        assert!(now_wib().ends_with("+07:00"));
        assert_eq!(today_wib().len(), 10);
        assert_eq!(today_wib_plus_days(60).len(), 10);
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
        assert!(!Role::Admin.can_issue_letters());
        assert!(Role::Receptionist.can_view_revenue_report());
        assert!(!Role::Receptionist.can_view_stock_report());
        assert!(Role::Assistant.can_view_stock_report());
        assert!(!Role::Assistant.can_view_revenue_report());
        assert!(Role::Admin.can_manage_backup());
        assert!(!Role::Doctor.can_manage_backup());
    }
}
