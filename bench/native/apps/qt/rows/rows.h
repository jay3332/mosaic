#pragma once

#include <QAbstractListModel>
#include <QSortFilterProxyModel>
#include <qqmlregistration.h>

/// The rows. Their labels are those of bench/web/shared/data.js.
class AllRows : public QAbstractListModel
{
    Q_OBJECT

public:
    enum Role { IdRole = Qt::UserRole, LabelRole };

    explicit AllRows(int count, QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

private:
    QStringList m_labels;
};

/// Those of the rows whose label contains the text of the filter.
class Rows : public QSortFilterProxyModel
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(int total READ total CONSTANT)

public:
    explicit Rows(QObject *parent = nullptr);

    int total() const { return sourceModel()->rowCount(); }
};
