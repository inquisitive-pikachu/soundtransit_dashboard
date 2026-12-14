import socket
import json

HOST, PORT = "192.168.4.1", 80

# Create a socket (SOCK_STREAM means a TCP socket)
sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)

try:
    ssid, pwd = input("SSID: "), input("Password: ")
    sock.connect((HOST, PORT))
    sock.send(bytes(json.dumps({
        "wifi": {
            "ssid": ssid, 
            "pwd": pwd
        }
    }), 'UTF-8'))

    print(sock.recv(128).decode("UTF-8"))
except Exception as e:
    print("Failed to send WiFi credentials with error", e)
finally:
    sock.close()

