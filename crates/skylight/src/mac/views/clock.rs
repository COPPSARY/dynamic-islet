//! Local time as the Mac is set to show it.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

/// The locale of the chosen language. None in English, which follows the Mac.
fn own_locale() -> Option<Retained<AnyObject>> {
    let name = if crate::i18n::chinese() {
        "zh_CN"
    } else if crate::i18n::turkish() {
        "tr_TR"
    } else if crate::i18n::khmer() {
        "km_KH"
    } else {
        return None;
    };
    Some(unsafe { msg_send![class!(NSLocale), localeWithLocaleIdentifier: &*NSString::from_str(name)] })
}

fn own_time(date: &AnyObject, locale: &AnyObject) -> String {
    unsafe {
        // How this Mac writes a short time says whether it counts to 12 or 24.
        let own: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        let _: () = msg_send![&*own, setTimeStyle: 1usize];
        let pattern: Retained<NSString> = msg_send![&*own, dateFormat];
        let shape = if pattern.to_string().contains(['H', 'k']) {
            "HH:mm"
        } else if crate::i18n::chinese() {
            "ah:mm"
        } else if crate::i18n::khmer() {
            "h:mm a"
        } else {
            "a h:mm"
        };
        let format: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        let _: () = msg_send![&*format, setLocale: locale];
        let _: () = msg_send![&*format, setDateFormat: &*NSString::from_str(shape)];
        let time: Retained<NSString> = msg_send![&*format, stringFromDate: date];
        time.to_string()
    }
}

/// The local date, to tell one day from the next.
pub(super) fn day(at: i64) -> String {
    unsafe {
        let date: Retained<AnyObject> = msg_send![class!(NSDate), dateWithTimeIntervalSince1970: at as f64];
        let format: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        // Else the year follows the calendar the Mac is set to.
        let fixed: Retained<AnyObject> =
            msg_send![class!(NSLocale), localeWithLocaleIdentifier: &*NSString::from_str("en_US_POSIX")];
        let _: () = msg_send![&*format, setLocale: &*fixed];
        let _: () = msg_send![&*format, setDateFormat: &*NSString::from_str("yyyy-MM-dd")];
        let day: Retained<NSString> = msg_send![&*format, stringFromDate: &*date];
        day.to_string()
    }
}

/// The weekday and the day of the month.
pub(super) fn date(at: i64) -> String {
    unsafe {
        let date: Retained<AnyObject> = msg_send![class!(NSDate), dateWithTimeIntervalSince1970: at as f64];
        let format: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        if let Some(own) = own_locale() {
            let _: () = msg_send![&*format, setLocale: &*own];
        }
        let _: () = msg_send![&*format, setLocalizedDateFormatFromTemplate: &*NSString::from_str("EEEd")];
        let text: Retained<NSString> = msg_send![&*format, stringFromDate: &*date];
        text.to_string()
    }
}

/// Local clock time, with the weekday when it is not soon.
pub(super) fn moment(at: i64, now: i64) -> String {
    unsafe {
        let date: Retained<AnyObject> = msg_send![class!(NSDate), dateWithTimeIntervalSince1970: at as f64];
        // No date and a short time, in the user's own hour style.
        let own = own_locale();
        let time: String = if let Some(own) = &own {
            own_time(&date, own)
        } else {
            let s: Retained<NSString> =
                msg_send![class!(NSDateFormatter), localizedStringFromDate: &*date, dateStyle: 0usize, timeStyle: 1usize];
            s.to_string()
        };
        if at - now < 20 * 3600 {
            return time;
        }
        let format: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        if let Some(own) = &own {
            let _: () = msg_send![&*format, setLocale: &**own];
        }
        let _: () = msg_send![&*format, setLocalizedDateFormatFromTemplate: &*NSString::from_str("EEE")];
        let day: Retained<NSString> = msg_send![&*format, stringFromDate: &*date];
        format!("{day} {time}")
    }
}
