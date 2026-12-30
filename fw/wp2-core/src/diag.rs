//! Non-personal hardware GPS and link diagnostics (`lv_submit` op 0x28, `Api::diag`).
//! Exposes hardware power/mode state, GSV SNR counts/max, GGA fix quality/sats/TTFF, and boolean
//! BLE/phone-link/Channel-K status flags—never keys, raw firmware pointers, or GPS coordinates.

pub const OP: u8 = 0x28;
pub const PAYLOAD_LEN: usize = 20;
pub const RECORD_LEN: usize = 4 + PAYLOAD_LEN;

pub const FLAG_BLE_CONNECTED: u8 = 1 << 0;
pub const FLAG_PHONE_LINKED: u8 = 1 << 1;
pub const FLAG_HOST_LISTENING: u8 = 1 << 2;
pub const FLAG_GPS_HELD: u8 = 1 << 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Diag {
    pub gps_state: [u8; 6],
    pub gps_snr_cnt: u32,
    pub gps_snr_nz: u8,
    pub gps_snr_max: u8,
    pub gps_fix: u8,
    pub gps_sats: u8,
    pub gps_ttff_s: u16,
    pub flags: u8,
    pub p62_nonzero: u8,
}

impl Diag {
    pub fn encode(&self, out: &mut [u8]) {
        if out.len() < PAYLOAD_LEN {
            return;
        }
        out[..6].copy_from_slice(&self.gps_state);
        out[6..10].copy_from_slice(&self.gps_snr_cnt.to_le_bytes());
        out[10] = self.gps_snr_nz;
        out[11] = self.gps_snr_max;
        out[12] = self.gps_fix;
        out[13] = self.gps_sats;
        out[14..16].copy_from_slice(&self.gps_ttff_s.to_le_bytes());
        out[16] = self.flags;
        out[17] = self.p62_nonzero;
        out[18] = 0;
        out[19] = 0;
    }

    pub fn decode(raw: &[u8; PAYLOAD_LEN]) -> Self {
        Self {
            gps_state: raw[..6].try_into().unwrap(),
            gps_snr_cnt: u32::from_le_bytes(raw[6..10].try_into().unwrap()),
            gps_snr_nz: raw[10],
            gps_snr_max: raw[11],
            gps_fix: raw[12],
            gps_sats: raw[13],
            gps_ttff_s: u16::from_le_bytes(raw[14..16].try_into().unwrap()),
            flags: raw[16],
            p62_nonzero: raw[17],
        }
    }
}

pub fn is_request(buf: &[u8]) -> bool {
    buf.len() == RECORD_LEN && buf[0] == OP && buf[1] == PAYLOAD_LEN as u8 && buf[2] == 0 && buf[3] == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_request_match() {
        let mut rec = [0u8; RECORD_LEN];
        rec[..4].copy_from_slice(&[OP, PAYLOAD_LEN as u8, 0, 0]);
        assert!(is_request(&rec));
        assert!(!is_request(&rec[..RECORD_LEN - 1]));

        let d = Diag {
            gps_state: [0, 1, 1, 2, 0, 0],
            gps_snr_cnt: 42,
            gps_snr_nz: 6,
            gps_snr_max: 37,
            gps_fix: 1,
            gps_sats: 9,
            gps_ttff_s: 28,
            flags: FLAG_BLE_CONNECTED | FLAG_HOST_LISTENING | FLAG_GPS_HELD,
            p62_nonzero: 1,
        };
        d.encode(&mut rec[4..]);
        let decoded = Diag::decode(rec[4..].try_into().unwrap());
        assert_eq!(decoded, d);
    }
}
