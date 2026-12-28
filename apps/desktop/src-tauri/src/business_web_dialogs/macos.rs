//! Extend only the business view's existing delegate. Inherited navigation,
//! permission and file-picker methods remain owned by the browser adapter.
use block2::{DynBlock, RcBlock};
use objc2::{
    ffi::{objc_getAssociatedObject, objc_setAssociatedObject, OBJC_ASSOCIATION_RETAIN_NONATOMIC},
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel},
    sel, MainThreadOnly,
};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSTextField};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString, NSURL};
use platform_core::ApiError;

fn panel(message: &NSString, cancel: bool) -> objc2::rc::Retained<NSAlert> {
    let marker = MainThreadMarker::new().expect("WebKit dialogs execute on the main thread");
    let alert = NSAlert::new(marker);
    alert.setMessageText(message);
    alert.addButtonWithTitle(&NSString::from_str(crate::ui_locale::text("确定")));
    if cancel {
        alert.addButtonWithTitle(&NSString::from_str(crate::ui_locale::text("取消")));
    }
    alert
}
extern "C" fn alert(
    _this: &AnyObject,
    _sel: Sel,
    _view: &AnyObject,
    message: &NSString,
    _frame: &AnyObject,
    complete: &DynBlock<dyn Fn()>,
) {
    panel(message, false).runModal();
    complete.call(());
}
extern "C" fn confirm(
    _this: &AnyObject,
    _sel: Sel,
    _view: &AnyObject,
    message: &NSString,
    _frame: &AnyObject,
    complete: &DynBlock<dyn Fn(Bool)>,
) {
    complete.call((Bool::new(
        panel(message, true).runModal() == NSAlertFirstButtonReturn,
    ),));
}
extern "C" fn prompt(
    _this: &AnyObject,
    _sel: Sel,
    _view: &AnyObject,
    message: &NSString,
    default: Option<&NSString>,
    _frame: &AnyObject,
    complete: &DynBlock<dyn Fn(*mut NSString)>,
) {
    let marker = MainThreadMarker::new().expect("WebKit dialogs execute on the main thread");
    let alert = panel(message, true);
    let input = NSTextField::initWithFrame(
        NSTextField::alloc(marker),
        NSRect::new(NSPoint::new(0., 0.), NSSize::new(320., 24.)),
    );
    if let Some(default) = default {
        input.setStringValue(default);
    }
    alert.setAccessoryView(Some(&input));
    if alert.runModal() == NSAlertFirstButtonReturn {
        let text = input.stringValue();
        complete.call((objc2::rc::Retained::as_ptr(&text).cast_mut(),));
    } else {
        complete.call((std::ptr::null_mut(),));
    }
}

// This association belongs to one business WKWebView. It holds only the
// runtime permission check and never retains the view or a granted decision.
static POINTER_LOCK_KEY: u8 = 0;
type LockPolicy = dyn Fn(*const NSURL) -> Bool;

extern "C" fn request_pointer_lock(
    _this: &AnyObject,
    _sel: Sel,
    view: &AnyObject,
    complete: &DynBlock<dyn Fn(Bool)>,
) {
    // WebKit checks user activation and focus, owns the cursor, and releases
    // it on Escape, loss of focus or navigation. Nothing hooks global input.
    let allowed = unsafe {
        let policy = objc_getAssociatedObject(view, (&raw const POINTER_LOCK_KEY).cast())
            .cast::<DynBlock<LockPolicy>>();
        let url: Option<Retained<NSURL>> = msg_send![view, URL];
        match (policy.as_ref(), url) {
            (Some(check), Some(url)) => check.call((Retained::as_ptr(&url),)),
            _ => Bool::NO,
        }
    };
    complete.call((allowed,));
}

pub(super) unsafe fn install(
    view: *mut std::ffi::c_void,
    pointer_lock: impl Fn(&tauri::Url) -> bool + 'static,
) -> Result<(), ApiError> {
    let fail = || ApiError::new("WEB_DIALOGS_UNAVAILABLE", "无法启用应用的系统对话框。");
    let raw_view = view.cast::<AnyObject>();
    let view = unsafe { raw_view.as_ref() }.ok_or_else(fail)?;
    let policy: RcBlock<LockPolicy> = RcBlock::new(move |url: *const NSURL| {
        // The URL is retained by request_pointer_lock for this synchronous call.
        let current = unsafe { url.as_ref() }
            .and_then(NSURL::absoluteString)
            .and_then(|value| tauri::Url::parse(&value.to_string()).ok());
        Bool::new(current.as_ref().is_some_and(&pointer_lock))
    });
    // Main thread only. The view owns this block until the view is destroyed.
    unsafe {
        objc_setAssociatedObject(
            raw_view,
            (&raw const POINTER_LOCK_KEY).cast(),
            RcBlock::as_ptr(&policy).cast(),
            OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
    }
    let delegate: *mut AnyObject = unsafe { msg_send![view, UIDelegate] };
    let delegate = unsafe { delegate.as_ref() }.ok_or_else(fail)?;
    let parent = delegate.class();
    if parent
        .name()
        .to_bytes()
        .starts_with(b"PandaBusinessDialogs_")
    {
        return Ok(());
    }
    let name = std::ffi::CString::new(format!(
        "PandaBusinessDialogs_{:x}",
        parent as *const AnyClass as usize
    ))
    .unwrap();
    let class = if let Some(class) = AnyClass::get(&name) {
        class
    } else {
        let mut builder = ClassBuilder::new(&name, parent).ok_or_else(fail)?;
        // Exact WKUIDelegate ABIs; the subclass adds no ivars and inherits all
        // other behavior, so changing this one main-thread instance is valid.
        unsafe {
            builder.add_method(sel!(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:), alert as extern "C" fn(_, _, _, _, _, _));
            builder.add_method(sel!(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:), confirm as extern "C" fn(_, _, _, _, _, _));
            builder.add_method(sel!(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:), prompt as extern "C" fn(_, _, _, _, _, _, _));
            // Optional WebKit SPI. Engines without this callback keep denying
            // pointer lock. The deprecated one-argument callback never grants it.
            builder.add_method(
                sel!(_webViewDidRequestPointerLock:completionHandler:),
                request_pointer_lock as extern "C" fn(_, _, _, _),
            );
        }
        builder.register()
    };
    unsafe {
        AnyObject::set_class(delegate, class);
        // WebKit snapshots respondsToSelector: when setting the UI delegate.
        let _: () = msg_send![view, setUIDelegate: delegate];
    }
    Ok(())
}
