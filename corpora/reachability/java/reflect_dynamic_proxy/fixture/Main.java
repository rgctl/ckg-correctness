package fixture;

import java.lang.reflect.*;

interface Api { void ping(); }
class RealService implements Api {
    public void ping() { System.out.println("RealService.ping"); }
    public void decoy() { System.out.println("RealService.decoy"); }
}
class Handler implements InvocationHandler {
    private final RealService delegate;
    Handler(RealService delegate) { this.delegate = delegate; }
    public Object invoke(Object proxy, Method m, Object[] args) throws Throwable {
        System.out.println("Handler.invoke");
        return m.invoke(delegate, args);
    }
}

public class Main {
    public static void callProxy(Api api) { api.ping(); }
    public static void main(String[] args) {
        Api proxy = (Api) Proxy.newProxyInstance(
            Api.class.getClassLoader(),
            new Class<?>[] { Api.class },
            new Handler(new RealService())
        );
        callProxy(proxy);
    }
}
