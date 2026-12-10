//! One round trip to an address, by the best means the container allows.
//!
//! ICMP echo through an unprivileged ping socket where the runtime
//! permits one, and a TCP connect where it does not. Most software
//! module runtimes start an app without CAP_NET_RAW, so the fallback is
//! the common case, and the report says which was used.

use std::net::{SocketAddr, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

pub struct Reach {
    ping: Option<OwnedFd>,
    timeout: Duration,
    sequence: u16,
}

impl Reach {
    pub fn new(timeout: Duration) -> Reach {
        // SAFETY: socket() takes no pointers; a non-negative result is a
        // descriptor this process owns.
        let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, libc::IPPROTO_ICMP) };
        let ping = (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) });
        if let Some(fd) = &ping {
            let tv = libc::timeval {
                tv_sec: timeout.as_secs() as _,
                tv_usec: timeout.subsec_micros() as _,
            };
            // SAFETY: tv outlives the call and the length is its size.
            unsafe {
                libc::setsockopt(
                    fd.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_RCVTIMEO,
                    &tv as *const _ as *const libc::c_void,
                    std::mem::size_of::<libc::timeval>() as libc::socklen_t,
                );
            }
        }
        Reach {
            ping,
            timeout,
            sequence: 0,
        }
    }

    pub fn method(&self) -> &'static str {
        if self.ping.is_some() {
            "icmp"
        } else {
            "tcp"
        }
    }

    pub fn round_trip(&mut self, to: SocketAddr) -> Option<Duration> {
        match (&self.ping, to) {
            (Some(fd), SocketAddr::V4(v4)) => {
                self.sequence = self.sequence.wrapping_add(1);
                echo(fd, *v4.ip(), self.sequence)
            }
            _ => {
                let started = Instant::now();
                TcpStream::connect_timeout(&to, self.timeout)
                    .ok()
                    .map(|_| started.elapsed())
            }
        }
    }
}

/// An echo request. The kernel fills in the identifier and the checksum
/// for a ping socket.
pub fn echo_request(sequence: u16) -> [u8; 16] {
    let mut p = [0u8; 16];
    p[0] = 8;
    p[6..8].copy_from_slice(&sequence.to_be_bytes());
    p
}

fn echo(fd: &OwnedFd, to: std::net::Ipv4Addr, sequence: u16) -> Option<Duration> {
    let packet = echo_request(sequence);
    let addr = libc::sockaddr_in {
        sin_family: libc::AF_INET as _,
        sin_port: 0,
        sin_addr: libc::in_addr {
            s_addr: u32::from(to).to_be(),
        },
        sin_zero: [0; 8],
    };
    let started = Instant::now();
    // SAFETY: packet and addr outlive the call and the lengths are theirs.
    let sent = unsafe {
        libc::sendto(
            fd.as_raw_fd(),
            packet.as_ptr() as *const libc::c_void,
            packet.len(),
            0,
            &addr as *const _ as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
        )
    };
    if sent < 0 {
        return None;
    }
    let mut buf = [0u8; 64];
    loop {
        // SAFETY: buf outlives the call and the length is its size.
        let n = unsafe {
            libc::recv(
                fd.as_raw_fd(),
                buf.as_mut_ptr() as *mut libc::c_void,
                buf.len(),
                0,
            )
        };
        if n < 8 {
            return None;
        }
        if buf[0] == 0 && buf[6..8] == sequence.to_be_bytes() {
            return Some(started.elapsed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_request_carries_type_and_sequence() {
        let p = echo_request(0x0102);
        assert_eq!((p[0], p[1]), (8, 0));
        assert_eq!(&p[6..8], &[1, 2]);
    }

    #[test]
    fn falls_back_to_tcp_and_times_a_connect() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut r = Reach {
            ping: None,
            timeout: Duration::from_secs(1),
            sequence: 0,
        };
        assert_eq!(r.method(), "tcp");
        assert!(r.round_trip(listener.local_addr().unwrap()).is_some());
        drop(listener);
    }
}
