package fixture;

import java.io.*;

class Payload implements Serializable {
    private static final long serialVersionUID = 1L;
    private void readObject(ObjectInputStream in) throws IOException, ClassNotFoundException {
        in.defaultReadObject();
        System.out.println("Payload.readObject");
    }
}

public class Main {
    public static void shutdownAction() { System.out.println("Main.shutdownAction"); }
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void deserialize() throws Exception {
        ByteArrayOutputStream baos = new ByteArrayOutputStream();
        try (ObjectOutputStream oos = new ObjectOutputStream(baos)) {
            oos.writeObject(new Payload());
        }
        try (ObjectInputStream ois = new ObjectInputStream(new ByteArrayInputStream(baos.toByteArray()))) {
            ois.readObject();
        }
    }
    public static void registerHook() {
        Runtime.getRuntime().addShutdownHook(new Thread(Main::shutdownAction));
    }
    public static void main(String[] args) throws Exception {
        deserialize();
        registerHook();
    }
}
