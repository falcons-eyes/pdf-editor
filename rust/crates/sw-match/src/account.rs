//! Account-number check: a document (an invoice) whose bank account differs from every account this
//! counterparty used before (its bank book copy, earlier invoices) is flagged before money is sent.
//! The counterparty is its business registration number, else its company name; accounts compare by HMAC.

use sw_index::fields::{norm_company, DocFields};
use sw_index::search::Index;

#[derive(Clone, Debug, PartialEq)]
pub struct AccountWarning {
    pub bank_now: Option<String>,
    pub last4_now: String,
    pub bank_before: Option<String>,
    pub last4_before: String,
    pub before_doc: String,
    /// RFC 3339
    pub before_at: String,
}

fn party(f: &DocFields) -> Option<String> {
    f.bizno.clone().map(|b| format!("biz:{b}")).or_else(|| f.company.as_deref().map(|c| format!("co:{}", norm_company(c))))
}

pub fn check_accounts(index: &Index, doc_id: &str, fields: &DocFields) -> Vec<AccountWarning> {
    let Some(me) = party(fields) else { return vec![] };
    if fields.accounts.is_empty() {
        return vec![];
    }
    let earlier: Vec<(&str, &DocFields, &str)> = index.all_fields().filter(|(d, f, _)| *d != doc_id && party(f).as_deref() == Some(me.as_str()) && !f.accounts.is_empty()).collect();
    if earlier.is_empty() {
        return vec![];
    }
    let known = earlier.iter().any(|(_, f, _)| f.accounts.iter().any(|a| fields.accounts.iter().any(|b| a.hmac == b.hmac)));
    if known {
        return vec![];
    }
    let (before_doc, bf, before_at) = earlier.iter().max_by_key(|(_, _, at)| *at).copied().unwrap();
    let (now, before) = (&fields.accounts[0], &bf.accounts[0]);
    vec![AccountWarning {
        bank_now: now.bank.clone(),
        last4_now: now.last4.clone(),
        bank_before: before.bank.clone(),
        last4_before: before.last4.clone(),
        before_doc: before_doc.to_string(),
        before_at: before_at.to_string(),
    }]
}

/// The warning as the app says it (spec copy).
pub fn message(w: &AccountWarning) -> String {
    let month: u32 = w.before_at.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(0);
    format!(
        "이 청구서의 계좌({} …-{})가 {}월에 받은 이 거래처 통장 사본({} …-{})과 달라요. 송금 전에 전화로 확인하세요.",
        w.bank_now.as_deref().unwrap_or("은행 모름"),
        w.last4_now,
        month,
        w.bank_before.as_deref().unwrap_or("은행 모름"),
        w.last4_before
    )
}
