// cite: bionic strerror.cpp#__sys_error_strings
pub const COUNT: usize = 134;

pub const TABLE: [Option<&str>; COUNT] = [
    Some("Success"),
    Some("Operation not permitted"),
    Some("No such file or directory"),
    Some("No such process"),
    Some("Interrupted system call"),
    Some("I/O error"),
    Some("No such device or address"),
    Some("Argument list too long"),
    Some("Exec format error"),
    Some("Bad file descriptor"),
    Some("No child processes"),
    Some("Try again"),
    Some("Out of memory"),
    Some("Permission denied"),
    Some("Bad address"),
    Some("Block device required"),
    Some("Device or resource busy"),
    Some("File exists"),
    Some("Cross-device link"),
    Some("No such device"),
    Some("Not a directory"),
    Some("Is a directory"),
    Some("Invalid argument"),
    Some("File table overflow"),
    Some("Too many open files"),
    Some("Inappropriate ioctl for device"),
    Some("Text file busy"),
    Some("File too large"),
    Some("No space left on device"),
    Some("Illegal seek"),
    Some("Read-only file system"),
    Some("Too many links"),
    Some("Broken pipe"),
    Some("Math argument out of domain of func"),
    Some("Math result not representable"),
    Some("Resource deadlock would occur"),
    Some("File name too long"),
    Some("No record locks available"),
    Some("Function not implemented"),
    Some("Directory not empty"),
    Some("Too many symbolic links encountered"),
    None,
    Some("No message of desired type"),
    Some("Identifier removed"),
    Some("Channel number out of range"),
    Some("Level 2 not synchronized"),
    Some("Level 3 halted"),
    Some("Level 3 reset"),
    Some("Link number out of range"),
    Some("Protocol driver not attached"),
    Some("No CSI structure available"),
    Some("Level 2 halted"),
    Some("Invalid exchange"),
    Some("Invalid request descriptor"),
    Some("Exchange full"),
    Some("No anode"),
    Some("Invalid request code"),
    Some("Invalid slot"),
    None,
    Some("Bad font file format"),
    Some("Device not a stream"),
    Some("No data available"),
    Some("Timer expired"),
    Some("Out of streams resources"),
    Some("Machine is not on the network"),
    Some("Package not installed"),
    Some("Object is remote"),
    Some("Link has been severed"),
    Some("Advertise error"),
    Some("Srmount error"),
    Some("Communication error on send"),
    Some("Protocol error"),
    Some("Multihop attempted"),
    Some("RFS specific error"),
    Some("Not a data message"),
    Some("Value too large for defined data type"),
    Some("Name not unique on network"),
    Some("File descriptor in bad state"),
    Some("Remote address changed"),
    Some("Can not access a needed shared library"),
    Some("Accessing a corrupted shared library"),
    Some(".lib section in a.out corrupted"),
    Some("Attempting to link in too many shared libraries"),
    Some("Cannot exec a shared library directly"),
    Some("Illegal byte sequence"),
    Some("Interrupted system call should be restarted"),
    Some("Streams pipe error"),
    Some("Too many users"),
    Some("Socket operation on non-socket"),
    Some("Destination address required"),
    Some("Message too long"),
    Some("Protocol wrong type for socket"),
    Some("Protocol not available"),
    Some("Protocol not supported"),
    Some("Socket type not supported"),
    Some("Operation not supported on transport endpoint"),
    Some("Protocol family not supported"),
    Some("Address family not supported by protocol"),
    Some("Address already in use"),
    Some("Cannot assign requested address"),
    Some("Network is down"),
    Some("Network is unreachable"),
    Some("Network dropped connection because of reset"),
    Some("Software caused connection abort"),
    Some("Connection reset by peer"),
    Some("No buffer space available"),
    Some("Transport endpoint is already connected"),
    Some("Transport endpoint is not connected"),
    Some("Cannot send after transport endpoint shutdown"),
    Some("Too many references: cannot splice"),
    Some("Connection timed out"),
    Some("Connection refused"),
    Some("Host is down"),
    Some("No route to host"),
    Some("Operation already in progress"),
    Some("Operation now in progress"),
    Some("Stale NFS file handle"),
    Some("Structure needs cleaning"),
    Some("Not a XENIX named type file"),
    Some("No XENIX semaphores available"),
    Some("Is a named type file"),
    Some("Remote I/O error"),
    Some("Quota exceeded"),
    Some("No medium found"),
    Some("Wrong medium type"),
    Some("Operation Canceled"),
    Some("Required key not available"),
    Some("Key has expired"),
    Some("Key has been revoked"),
    Some("Key was rejected by service"),
    Some("Owner died"),
    Some("State not recoverable"),
    Some("Operation not possible due to RF-kill"),
    Some("Memory page has hardware error"),
];

pub fn message(error: i32) -> Option<&'static str> {
    usize::try_from(error)
        .ok()
        .filter(|index| *index < COUNT)
        .and_then(|index| TABLE[index])
}

pub fn from_io_error(error: &std::io::Error) -> i32 {
    use std::io::ErrorKind;

    match error.kind() {
        ErrorKind::NotFound => 2,
        ErrorKind::Interrupted => 4,
        ErrorKind::ArgumentListTooLong => 7,
        ErrorKind::WouldBlock => 11,
        ErrorKind::OutOfMemory => 12,
        ErrorKind::PermissionDenied => 13,
        ErrorKind::ResourceBusy => 16,
        ErrorKind::AlreadyExists => 17,
        ErrorKind::CrossesDevices => 18,
        ErrorKind::NotADirectory => 20,
        ErrorKind::IsADirectory => 21,
        ErrorKind::InvalidInput | ErrorKind::InvalidData => 22,
        ErrorKind::ExecutableFileBusy => 26,
        ErrorKind::FileTooLarge => 27,
        ErrorKind::StorageFull => 28,
        ErrorKind::NotSeekable => 29,
        ErrorKind::ReadOnlyFilesystem => 30,
        ErrorKind::TooManyLinks => 31,
        ErrorKind::BrokenPipe => 32,
        ErrorKind::Deadlock => 35,
        ErrorKind::InvalidFilename => 36,
        ErrorKind::DirectoryNotEmpty => 39,
        ErrorKind::Unsupported => 95,
        ErrorKind::AddrInUse => 98,
        ErrorKind::AddrNotAvailable => 99,
        ErrorKind::NetworkDown => 100,
        ErrorKind::NetworkUnreachable => 101,
        ErrorKind::ConnectionAborted => 103,
        ErrorKind::ConnectionReset => 104,
        ErrorKind::NotConnected => 107,
        ErrorKind::TimedOut => 110,
        ErrorKind::ConnectionRefused => 111,
        ErrorKind::HostUnreachable => 113,
        ErrorKind::StaleNetworkFileHandle => 116,
        ErrorKind::QuotaExceeded => 122,
        _ => 5,
    }
}

pub fn describe(error: &std::io::Error) -> String {
    let code = from_io_error(error);
    message(code)
        .map(str::to_string)
        .unwrap_or_else(|| format!("Unknown error {code}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    const STABLE_KIND_CODES: &[(ErrorKind, i32)] = &[
        (ErrorKind::NotFound, 2),
        (ErrorKind::Interrupted, 4),
        (ErrorKind::ArgumentListTooLong, 7),
        (ErrorKind::WouldBlock, 11),
        (ErrorKind::OutOfMemory, 12),
        (ErrorKind::PermissionDenied, 13),
        (ErrorKind::ResourceBusy, 16),
        (ErrorKind::AlreadyExists, 17),
        (ErrorKind::CrossesDevices, 18),
        (ErrorKind::NotADirectory, 20),
        (ErrorKind::IsADirectory, 21),
        (ErrorKind::InvalidInput, 22),
        (ErrorKind::InvalidData, 22),
        (ErrorKind::ExecutableFileBusy, 26),
        (ErrorKind::FileTooLarge, 27),
        (ErrorKind::StorageFull, 28),
        (ErrorKind::NotSeekable, 29),
        (ErrorKind::ReadOnlyFilesystem, 30),
        (ErrorKind::TooManyLinks, 31),
        (ErrorKind::BrokenPipe, 32),
        (ErrorKind::Deadlock, 35),
        (ErrorKind::InvalidFilename, 36),
        (ErrorKind::DirectoryNotEmpty, 39),
        (ErrorKind::Unsupported, 95),
        (ErrorKind::AddrInUse, 98),
        (ErrorKind::AddrNotAvailable, 99),
        (ErrorKind::NetworkDown, 100),
        (ErrorKind::NetworkUnreachable, 101),
        (ErrorKind::ConnectionAborted, 103),
        (ErrorKind::ConnectionReset, 104),
        (ErrorKind::NotConnected, 107),
        (ErrorKind::TimedOut, 110),
        (ErrorKind::ConnectionRefused, 111),
        (ErrorKind::HostUnreachable, 113),
        (ErrorKind::StaleNetworkFileHandle, 116),
        (ErrorKind::QuotaExceeded, 122),
    ];

    #[test]
    fn maps_every_stable_error_kind_to_its_linux_code() {
        for (kind, expected) in STABLE_KIND_CODES {
            let error = Error::new(*kind, "host detail");
            assert_eq!(from_io_error(&error), *expected, "{kind:?}");
        }
    }

    #[test]
    fn maps_not_connected_to_enotconn_not_econnrefused() {
        let error = Error::new(ErrorKind::NotConnected, "host detail");
        assert_eq!(from_io_error(&error), 107);
        assert_ne!(from_io_error(&error), 111);
    }

    #[test]
    fn maps_uncategorized_kind_to_eio() {
        let error = Error::new(ErrorKind::Other, "host detail");
        assert_eq!(from_io_error(&error), 5);
    }

    #[test]
    fn every_mapped_code_has_a_guest_message() {
        for (kind, code) in STABLE_KIND_CODES {
            assert!(
                message(*code).is_some(),
                "{kind:?} mapped to {code} without a message"
            );
        }
        assert!(message(5).is_some());
    }

    #[test]
    fn describe_returns_guest_text_and_never_the_host_detail() {
        for (kind, _) in STABLE_KIND_CODES {
            let error = Error::new(*kind, "host detail that must not reach the guest");
            let described = describe(&error);
            assert!(
                !described.contains("host detail"),
                "{kind:?} leaked host text"
            );
            assert!(
                !described.starts_with("Unknown error"),
                "{kind:?} lost its message"
            );
        }
    }

    #[test]
    fn describe_reports_an_unmapped_code_instead_of_panicking() {
        assert_eq!(message(-1), None);
        assert_eq!(message(i32::MIN), None);
        assert_eq!(message(COUNT as i32), None);
        assert_eq!(message(i32::MAX), None);
    }

    #[test]
    fn message_is_empty_only_for_the_unused_linux_codes() {
        let empty: Vec<i32> = (0..COUNT as i32)
            .filter(|code| message(*code).is_none())
            .collect();
        assert_eq!(empty, vec![41, 58]);
    }
}
