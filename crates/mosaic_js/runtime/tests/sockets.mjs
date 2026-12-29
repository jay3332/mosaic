// A small WebSocket server for the tests of `socket.js`, beside the pages. It sends back what it gets.
import { createHash } from 'node:crypto';

/** By the last part of the path: `no` is refused, `slow` gets no answer, and `c` is told the code with which the last connection was closed. */
export const sockets = server => {
  let last = 0;
  server.on('upgrade', (request, socket) => {
    const path = request.url.split('/').pop(), send = (kind, data) => socket.write(Buffer.concat([Buffer.from([128 | kind, data.length]), data]));
    socket.on('error', () => {});
    if (path === 'slow') return;
    if (path === 'no') return socket.end('HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n');
    const key = request.headers['sec-websocket-key'], accept = createHash('sha1').update(key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64');
    const protocol = request.headers['sec-websocket-protocol']?.split(',')[0];
    socket.write(`HTTP/1.1 101 Yes\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n${protocol ? `Sec-WebSocket-Protocol: ${protocol}\r\n` : ''}\r\n`);
    let bytes = Buffer.alloc(0), isClosing = false;
    socket.on('data', part => {
      bytes = Buffer.concat([bytes, part]);
      // Only short messages, in one frame each.
      while (bytes.length >= 6 && bytes.length >= 6 + (bytes[1] & 127)) {
        const kind = bytes[0] & 15, size = bytes[1] & 127, mask = bytes.subarray(2, 6), data = Buffer.from(bytes.subarray(6, 6 + size).map((byte, i) => byte ^ mask[i % 4]));
        bytes = bytes.subarray(6 + size);
        if (kind === 8) last = size ? data.readUInt16BE() : 1005, isClosing || send(8, data), socket.end();
        else if (`${data}` === 'close') isClosing = true, send(8, Buffer.concat([Buffer.from([15, 161]), Buffer.from('enough')]));
        else send(kind, `${data}` === 'last' && path === 'c' ? Buffer.from(`${last}`) : data);
      }
    });
  });
};
