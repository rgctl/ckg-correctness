module fixture.jpms {
    uses app.Spi;
    provides app.Spi with app.Impl;
}
