// WasmFS sockets and blocking poll() (nix/emscripten-wasmfs-sockets.patch),
// built with -sWASMFS -sJSPI and run by node against wsecho.mjs.
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>

static struct addrinfo* resolve(const char* host, const char* port) {
  struct addrinfo hints = {0};
  struct addrinfo* res;
  hints.ai_family = AF_INET;
  hints.ai_socktype = SOCK_STREAM;
  assert(getaddrinfo(host, port, &hints, &res) == 0);
  return res;
}

static int connected_socket(const char* host, const char* port) {
  struct addrinfo* res = resolve(host, port);
  int fd = socket(AF_INET, SOCK_STREAM, 0);
  assert(fd >= 0);
  assert(fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK) == 0);
  // Like SOCKFS, connect() returns at once; the WebSocket opens later.
  assert(connect(fd, res->ai_addr, res->ai_addrlen) == 0);
  freeaddrinfo(res);
  return fd;
}

static int so_error(int fd) {
  int err = -1;
  socklen_t len = sizeof err;
  assert(getsockopt(fd, SOL_SOCKET, SO_ERROR, &err, &len) == 0);
  return err;
}

int main(void) {
  char buf[64];

  // A host name with a path, as TDLib passes "venus.web.telegram.org/apiws".
  int fd = connected_socket("localhost/echo", "8765");
  struct stat st;
  assert(fstat(fd, &st) == 0 && S_ISSOCK(st.st_mode));
  assert(read(fd, buf, sizeof buf) == -1 && errno == EAGAIN);

  struct pollfd p = {fd, POLLOUT, 0};
  assert(poll(&p, 1, 5000) == 1 && p.revents == POLLOUT);
  assert(so_error(fd) == 0);
  printf("open\n");

  assert(write(fd, "hello", 5) == 5);
  p.events = POLLIN;
  assert(poll(&p, 1, 5000) == 1 && (p.revents & POLLIN));
  int avail = 0;
  assert(ioctl(fd, FIONREAD, &avail) == 0 && avail == 5);
  // A short recv keeps the rest of the message for the next read.
  assert(recv(fd, buf, 3, 0) == 3 && memcmp(buf, "hel", 3) == 0);
  assert(read(fd, buf, sizeof buf) == 2 && memcmp(buf, "lo", 2) == 0);
  printf("echo\n");

  struct sockaddr_in peer;
  socklen_t len = sizeof peer;
  assert(getpeername(fd, (struct sockaddr*)&peer, &len) == 0);
  assert(ntohs(peer.sin_port) == 8765);

  // The server closes: readable with a hangup, then end of stream.
  assert(send(fd, "close", 5, 0) == 5);
  p.events = POLLIN;
  assert(poll(&p, 1, 5000) == 1 && (p.revents & POLLHUP));
  assert(read(fd, buf, sizeof buf) == 0);
  assert(close(fd) == 0);
  printf("closed\n");

  // A refused connection is writable with the error in SO_ERROR.
  fd = connected_socket("127.0.0.1", "1");
  p.fd = fd;
  p.events = POLLOUT;
  assert(poll(&p, 1, 5000) == 1 && (p.revents & POLLOUT));
  assert(so_error(fd) == ECONNREFUSED);
  assert(so_error(fd) == 0);
  close(fd);
  printf("refused\n");

  // poll() waits for its timeout, and wakes when a pipe gets data.
  int pipefd[2];
  assert(pipe(pipefd) == 0);
  struct pollfd pp = {pipefd[0], POLLIN, 0};
  assert(poll(&pp, 1, 50) == 0);
  assert(write(pipefd[1], "x", 1) == 1);
  assert(poll(&pp, 1, 50) == 1 && pp.revents == POLLIN);
  printf("pipe\n");

  // Not a socket.
  assert(getsockopt(pipefd[0], SOL_SOCKET, SO_ERROR, buf, &len) == -1 &&
         errno == ENOTSOCK);
  printf("done\n");
  return 0;
}
