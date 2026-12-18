package fixture;

import java.lang.invoke.*;

class Service {
    public void ping() { System.out.println("Service.ping"); }
    public void decoy() { System.out.println("Service.decoy"); }
}

public class Main {
    public static void invoke(Service s) throws Throwable {
        MethodHandle mh = MethodHandles.lookup().findVirtual(
            Service.class, "ping", MethodType.methodType(void.class)
        );
        mh.invokeExact(s); // @call mh_call
    }
    public static void main(String[] args) throws Throwable { invoke(new Service()); }
}
