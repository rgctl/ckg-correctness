package fixture;

import java.lang.reflect.Method;

class Service {
    public Service() { System.out.println("Service.<init>"); }
    public void ping() { System.out.println("Service.ping"); }
    public void decoy() { System.out.println("Service.decoy"); }
}

public class Main {
    public static Service construct() throws Exception {
        Class<?> c = Class.forName("fixture.Service");
        return (Service) c.getDeclaredConstructor().newInstance();
    }
    public static void invoke(Service s) throws Exception {
        Method m = Service.class.getMethod("ping");
        m.invoke(s); // @call reflect_call
    }
    public static void main(String[] args) throws Exception {
        Service s = construct();
        invoke(s);
    }
}
