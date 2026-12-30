package dev.mosaic;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.ConnectException;
import java.net.HttpURLConnection;
import java.net.NoRouteToHostException;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.net.UnknownHostException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.zip.ZipException;

/** Requests. Only in programs that send some. */
final class Web {
    /** Connections whose answers come in parts, by their numbers. Null until there is one. */
    private static final Map<Integer, HttpURLConnection> open = new HashMap<>();
    /** How many bytes of their bodies have left. */
    private static final Map<Integer, Integer> sent = new HashMap<>();
    private static int opened;

    private Web() {}

    /**
     * Sends a request and waits for the answer.
     *
     * @param headers a name, its value, and so on
     * @param redirects whether an answer that leads elsewhere is followed, which is only for what is asked without a body and without secrets
     * @param most how many bytes of the answer are wanted
     * @param number from `begin` for an answer in parts: `next` gives its body, and `timeout` is that of each step. Otherwise 0
     * @return the status, the headers as names and values, the body, and the address that answered
     */
    static Object[] send(String address, String method, String[] headers, byte[] body, int timeout, boolean redirects, int most, int number) throws IOException {
        long end = System.nanoTime() + (number == 0 ? timeout * 1_000_000L : Long.MAX_VALUE / 2);
        // The class follows redirects, but not from http to https, which are the most common ones.
        for (int followed = 0; ; followed++) {
            HttpURLConnection connection = (HttpURLConnection) new URL(address).openConnection();
            boolean stays = false;
            try {
                if (number != 0) {
                    keep(number, connection);
                }
                connection.setConnectTimeout(Math.min(timeout, left(end)));
                connection.setReadTimeout(Math.min(timeout, left(end)));
                setMethod(connection, method);
                connection.setInstanceFollowRedirects(false);
                connection.setUseCaches(false);
                for (int i = 0; i < headers.length; i += 2) {
                    connection.addRequestProperty(headers[i], headers[i + 1]);
                }
                if (body.length > 0) {
                    connection.setDoOutput(true);
                    connection.setFixedLengthStreamingMode(body.length);
                    try (OutputStream out = connection.getOutputStream()) {
                        for (int at = 0; at < body.length; ) {
                            int count = Math.min(body.length - at, 1 << 16);
                            out.write(body, at, count);
                            at += count;
                            synchronized (open) {
                                if (open.containsKey(number)) {
                                    sent.put(number, at);
                                }
                            }
                        }
                    }
                }
                connection.setReadTimeout(Math.min(timeout, left(end)));
                int status = connection.getResponseCode();
                String to = connection.getHeaderField("Location");
                boolean isRedirect = status == 301 || status == 302 || status == 303 || status == 307 || status == 308;
                if (redirects && isRedirect && to != null) {
                    if (followed == 20) {
                        throw new IOException("The server sent the program to other addresses without end");
                    }
                    URL next = new URL(new URL(address), to);
                    if (!next.getProtocol().equals("http") && !next.getProtocol().equals("https")) {
                        throw new IOException("The server sent the program to an address that isn't a web address");
                    }
                    address = next.toString();
                    continue;
                }
                List<String> got = new ArrayList<>();
                for (Map.Entry<String, List<String>> header : connection.getHeaderFields().entrySet()) {
                    if (header.getKey() != null) {
                        for (String value : header.getValue()) {
                            got.add(header.getKey());
                            got.add(value);
                        }
                    }
                }
                stays = number != 0;
                byte[] all = stays ? new byte[0] : read(connection, status, end, most);
                return new Object[] {new int[] {status}, got.toArray(new String[0]), all, address};
            } finally {
                if (!stays) {
                    connection.disconnect();
                }
            }
        }
    }

    /** The number for an answer in parts, which `close` ends at any time. */
    static int begin() {
        synchronized (open) {
            open.put(++opened, null);
            return opened;
        }
    }

    private static void keep(int number, HttpURLConnection connection) throws IOException {
        synchronized (open) {
            if (!open.containsKey(number)) {
                throw new IOException("closed");
            }
            open.put(number, connection);
        }
    }

    /** How many bytes of the body have left that goes with this number. */
    static int sent(int number) {
        synchronized (open) {
            Integer count = sent.get(number);
            return count == null ? 0 : count;
        }
    }

    /** Waits for more of an answer. Nothing at its end. */
    static byte[] next(int number) throws IOException {
        HttpURLConnection connection;
        synchronized (open) {
            connection = open.get(number);
        }
        if (connection == null) {
            return new byte[0];
        }
        try {
            InputStream in = body(connection, connection.getResponseCode());
            byte[] part = new byte[1 << 16];
            int count = in == null ? -1 : in.read(part);
            return Arrays.copyOf(part, Math.max(count, 0));
        } catch (SocketTimeoutException | ZipException error) {
            throw error;
        } catch (IOException error) {
            // It broke in the middle.
            throw new ConnectException(error.toString());
        }
    }

    /** Ends an answer in parts, also while another thread waits for something of it. */
    static void close(int number) {
        HttpURLConnection connection;
        synchronized (open) {
            connection = open.remove(number);
            sent.remove(number);
        }
        if (connection != null) {
            connection.disconnect();
        }
    }

    private static int left(long end) throws SocketTimeoutException {
        long ms = (end - System.nanoTime()) / 1_000_000L;
        if (ms <= 0) {
            throw new SocketTimeoutException();
        }
        return (int) Math.min(ms, Integer.MAX_VALUE);
    }

    private static void setMethod(HttpURLConnection connection, String method) throws IOException {
        try {
            connection.setRequestMethod(method);
        } catch (java.net.ProtocolException error) {
            // PATCH, which only the class from 2014 and later knows.
            connection.setRequestMethod("POST");
            connection.setRequestProperty("X-HTTP-Method-Override", method);
        }
    }

    private static InputStream body(HttpURLConnection connection, int status) throws IOException {
        return status >= 400 ? connection.getErrorStream() : connection.getInputStream();
    }

    private static byte[] read(HttpURLConnection connection, int status, long end, int most) throws IOException {
        InputStream in = body(connection, status);
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        if (in != null) {
            byte[] part = new byte[1 << 16];
            for (int count; all.size() < most && (count = in.read(part)) >= 0; ) {
                all.write(part, 0, Math.min(count, most - all.size()));
                connection.setReadTimeout(left(end));
            }
        }
        return all.toByteArray();
    }

    /** What an error of `send` or `next` means: 0 no connection, 1 too slow, 2 something else. */
    static int kind(Throwable error) {
        if (error instanceof SocketTimeoutException) {
            return 1;
        }
        boolean isOffline = error instanceof UnknownHostException || error instanceof ConnectException || error instanceof NoRouteToHostException;
        return isOffline ? 0 : 2;
    }
}
